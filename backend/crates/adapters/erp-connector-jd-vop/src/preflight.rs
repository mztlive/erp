//! 按原冻结行实际数量、四级地址、明确单价与批准运费读取下单资格。
use std::collections::BTreeMap;

use async_trait::async_trait;
use erp_core::common::time::Instant;
use erp_core::money::{Amount, UnitPrice, round_to_cent};
use erp_supply::ports::connector::address::SupplierAddressSource;
use erp_supply::ports::connector::common::{ConnectorResult, Snapshot};
use erp_supply::ports::connector::order::{CreateOrder, OrderLine};
use erp_supply::ports::connector::preflight::{OrderPreflight, PreflightLine, PreflightProof};
use rust_decimal::Decimal;

use super::delivery::{area, line_quantities, observed};
use super::order_payload::submit;
use super::transform::{percentage, purchase_limits};
use super::transport::{JdVopReadRequest, ReadClient};
use super::wire::{SellPrice, SkuDetail};
use super::wire_order::{Balance, SaleEligibility, Stock};
use super::{JdVopConnector, protocol_required};

#[async_trait]
impl OrderPreflight for JdVopConnector {
    async fn inspect(&self, request: &CreateOrder) -> ConnectorResult<Snapshot<PreflightProof>> {
        let profile = self.profile.as_ref().ok_or_else(protocol_required)?;
        submit(request, profile)?;
        self.validate_choice(request)?;

        let address = request
            .delivery_context
            .supplier_address
            .as_ref()
            .ok_or_else(crate::errors::ordering::shipping_address_confirmation_invalid)?;
        if !SupplierAddressSource::validate(self, address).await?.value {
            return Err(crate::errors::ordering::shipping_address_invalid());
        }

        let reader = self.reader.as_ref().ok_or_else(protocol_required)?;
        let lines = line_quantities(&request.lines)?;
        let area = area(&request.delivery_context)?;
        let eligibility: Vec<SaleEligibility> = reader
            .read(JdVopReadRequest::SaleEligibility { lines: lines.clone(), area: area.clone() })
            .await?;
        let stock: Vec<Stock> = reader.read(JdVopReadRequest::Stock { lines, area }).await?;
        verify_eligibility(request, &eligibility, &stock)?;

        let result = self.verify_line_prices(request).await?;
        let shipping = self.freight(&request.delivery_context, &request.lines).await?;
        let goods = goods_amount(&result)?;
        let payable = goods
            .to_decimal()
            .checked_add(shipping.to_decimal())
            .ok_or_else(crate::errors::ordering::inspect_invalid)?;
        let payable: Amount =
            payable.to_string().parse().map_err(|_| crate::errors::ordering::preflight_invalid())?;

        let balance: Balance = reader.read(JdVopReadRequest::Balance).await?;
        let available: Decimal = balance
            .balance_info
            .ok_or_else(crate::errors::ordering::deposit_balance_missing)?
            .remain_limit
            .0
            .parse()
            .map_err(|_| crate::errors::ordering::deposit_balance_invalid())?;

        let proof = PreflightProof {
            delivery_context: request.delivery_context.clone(),
            lines: result,
            goods_amount: goods,
            shipping_amount: shipping,
            payable_amount: payable,
            remote_payment_available: available >= payable.to_decimal(),
            valid_until: None,
        };
        proof
            .validate(request, Instant::now())
            .map_err(|_| crate::errors::ordering::freight_quantity_invalid())?;
        Ok(observed(proof))
    }
}

impl JdVopConnector {
    async fn verify_line_prices(&self, request: &CreateOrder) -> ConnectorResult<Vec<PreflightLine>> {
        let reader = self.reader.as_ref().ok_or_else(protocol_required)?;
        let mut result = Vec::new();
        for line in &request.lines {
            result.push(Self::verify_line_price(reader, line).await?);
        }
        Ok(result)
    }

    async fn verify_line_price(reader: &ReadClient, line: &OrderLine) -> ConnectorResult<PreflightLine> {
        if let Some(terms) = &line.source_purchase_terms {
            terms
                .ensure_quantity(line.quantity)
                .map_err(|_| crate::errors::ordering::quantity_frozen_invalid())?;
            terms
                .ensure_automatic_order()
                .map_err(|_| crate::errors::ordering::product_additional_unsupported())?;
        }

        let detail: SkuDetail = reader
            .read(JdVopReadRequest::Detail { sku_id: line.sku.spec_id.clone(), query_ext_set: vec![13] })
            .await?;
        if detail.sku_id.0 != line.sku.spec_id {
            return Err(crate::errors::ordering::product_data_mismatch());
        }
        purchase_limits(&detail)?
            .ensure_quantity(line.quantity)
            .map_err(|_| crate::errors::ordering::procurement_quantity_invalid())?;
        let source_unit = detail
            .sale_unit
            .as_deref()
            .map(str::trim)
            .filter(|unit| !unit.is_empty())
            .ok_or_else(crate::errors::ordering::unit_invalid)?;

        let unit_price = Self::current_price(reader, line).await?;
        Ok(PreflightLine {
            line_id: line.line_id.clone(),
            sku: line.sku.clone(),
            quantity: line.quantity,
            unit_price,
            source_unit: Some(source_unit.into()),
            quantity_satisfied: true,
            purchase_allowed: true,
        })
    }

    async fn current_price(reader: &ReadClient, line: &OrderLine) -> ConnectorResult<UnitPrice> {
        let price: Vec<SellPrice> = reader
            .read(JdVopReadRequest::Price {
                sku_id: line.sku.spec_id.clone(),
                quantity: line.quantity.to_string(),
            })
            .await?;
        let price = price
            .first()
            .filter(|_| price.len() == 1)
            .ok_or_else(crate::errors::ordering::quantity_procurement_missing)?;
        if !price.purchase_restrictions()?.is_empty() {
            return Err(crate::errors::ordering::quote_user_unsupported());
        }

        let unit_price: UnitPrice = price
            .sale_price
            .as_ref()
            .ok_or_else(crate::errors::ordering::quantity_procurement_invalid)?
            .0
            .parse()
            .map_err(|_| crate::errors::ordering::unit_price_format_invalid())?;
        if price.sku_id.0 != line.sku.spec_id || unit_price != line.approved_unit_price {
            return Err(crate::errors::ordering::procurement_quote_mismatch());
        }
        verify_tax(line, price)?;
        Ok(unit_price)
    }
}

fn verify_eligibility(
    request: &CreateOrder,
    eligibility: &[SaleEligibility],
    stock: &[Stock],
) -> ConnectorResult<()> {
    let original_count = eligibility.len();
    let eligibility =
        eligibility.iter().map(|value| (value.sku_id.0.as_str(), value)).collect::<BTreeMap<_, _>>();
    let inventory = stock.iter().map(|value| (value.sku_id.0.as_str(), value)).collect::<BTreeMap<_, _>>();
    if eligibility.len() != request.lines.len()
        || eligibility.len() != original_count
        || inventory.len() != request.lines.len()
        || stock.len() != inventory.len()
    {
        return Err(crate::errors::ordering::inventory_verification_invalid());
    }

    for line in &request.lines {
        let eligibility = eligibility
            .get(line.sku.spec_id.as_str())
            .ok_or_else(crate::errors::ordering::verification_product_missing)?;
        let stock = inventory
            .get(line.sku.spec_id.as_str())
            .ok_or_else(crate::errors::ordering::inventory_verification_missing)?;
        if eligibility.can_purchase.0 != "true" {
            return Err(crate::errors::ordering::product_inventory_invalid());
        }
        match stock.stock_state_type.0.as_str() {
            "33" => {},
            "39" | "40" => return Err(crate::errors::ordering::product_missing()),
            _ => return Err(crate::errors::ordering::product_inventory_unverified()),
        }
        let remain: i32 =
            stock.remain_num.0.parse().map_err(|_| crate::errors::ordering::inventory_quantity_invalid())?;
        if remain < -1 || (remain >= 0 && Decimal::from(remain) < line.quantity.to_decimal()) {
            return Err(crate::errors::ordering::procurement_quantity_unavailable());
        }
    }
    Ok(())
}

fn goods_amount(lines: &[PreflightLine]) -> ConnectorResult<Amount> {
    let sum = lines
        .iter()
        .try_fold(Decimal::ZERO, |total, line| {
            line.unit_price
                .to_decimal()
                .checked_mul(line.quantity.to_decimal())
                .map(round_to_cent)
                .and_then(|value| total.checked_add(value))
        })
        .ok_or_else(crate::errors::ordering::product_amount_overflow)?;
    sum.to_string().parse().map_err(|_| crate::errors::ordering::product_amount_precision())
}

fn verify_tax(line: &OrderLine, price: &SellPrice) -> ConnectorResult<()> {
    let original = line
        .source_purchase_terms
        .as_ref()
        .and_then(|terms| terms.quote_context.as_ref())
        .and_then(|context| context.tax_rate);
    if original.is_some() && percentage(price.tax_rate_percentage.as_ref())? != original {
        return Err(crate::errors::ordering::source_tax_rate_changed());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use erp_supply::entity::source_purchase::SourcePurchaseTerms;
    use erp_supply::ports::connector::common::{ActionKey, SupplierSku};
    use erp_supply::ports::connector::offer::DeliveryContext;
    use erp_supply::ports::connector::order::{DeliveryChoice, DeliveryMethod, Recipient};
    use serde_json::{Value, json};

    use super::super::transport::JdVopReadTransport;
    use super::*;

    struct Transport {
        detail: Value,
        price: Value,
        requests: Mutex<Vec<JdVopReadRequest>>,
    }

    #[async_trait]
    impl JdVopReadTransport for Transport {
        async fn read(&self, request: &JdVopReadRequest) -> ConnectorResult<Vec<u8>> {
            self.requests.lock().unwrap().push(request.clone());
            let result = match request {
                JdVopReadRequest::Detail { query_ext_set, .. } => {
                    assert_eq!(query_ext_set, &[13]);
                    self.detail.clone()
                },
                JdVopReadRequest::Price { quantity, .. } => {
                    assert_eq!(quantity, "8");
                    self.price.clone()
                },
                _ => panic!("unexpected preflight request"),
            };
            let key = format!("{}_responce", request.method().replace('.', "_"));
            Ok(serde_json::to_vec(
                &json!({key:{"openRpcResult":{"success":true,"resultCode":"0000","result":result}}}),
            )
            .unwrap())
        }
    }

    fn line(quantity: &str) -> OrderLine {
        OrderLine {
            line_id: "original-line".into(),
            sku: SupplierSku { product_id: None, spec_id: "123".into() },
            quantity: quantity.parse().unwrap(),
            approved_unit_price: "10".parse().unwrap(),
            source_purchase_terms: Some(SourcePurchaseTerms {
                quantity_multiple: Some("2".parse().unwrap()),
                ..Default::default()
            }),
            attributes: vec![],
        }
    }

    fn reader(detail: Value) -> (ReadClient, Arc<Transport>) {
        let transport = Arc::new(Transport {
            detail,
            price: json!([{"skuId":"123","salePrice":"10"}]),
            requests: Mutex::new(vec![]),
        });
        (ReadClient::new(transport.clone(), 2, 100, 5), transport)
    }

    #[tokio::test]
    async fn actual_preflight_returns_latest_unit_and_rechecks_current_multiple() {
        let detail =
            json!({"skuId":"123","skuName":"x","lowestBuy":"2","saleUnit":"pack","skuExtMap":{"sfbsgm":"4"}});
        let (reader, transport) = reader(detail);
        let checked = JdVopConnector::verify_line_price(&reader, &line("8")).await.unwrap();
        assert_eq!(checked.source_unit.as_deref(), Some("pack"));
        assert_eq!(checked.quantity, "8".parse().unwrap());
        assert_eq!(transport.requests.lock().unwrap().len(), 2);

        let error = JdVopConnector::verify_line_price(&reader, &line("6")).await.unwrap_err();
        assert!(error.summary.contains("整倍数"));
        assert_eq!(transport.requests.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn missing_latest_unit_blocks_before_price_or_any_write() {
        for unit in [Value::Null, json!(" ")] {
            let (reader, transport) = reader(json!({"skuId":"123","skuName":"x","saleUnit":unit}));
            let error = JdVopConnector::verify_line_price(&reader, &line("8")).await.unwrap_err();
            assert!(error.summary.contains("订购单位未取得"));
            assert_eq!(transport.requests.lock().unwrap().len(), 1);
        }
    }

    #[tokio::test]
    async fn current_promotional_quote_is_blocked_even_if_old_frozen_price_matches() {
        for flags in [
            json!({"hasPromotion":true,"promotionType":2}),
            json!({"hasPromotion":true,"promotionType":1}),
            json!({"promotionType":99}),
        ] {
            let mut price = json!({"skuId":"123","salePrice":"10"});
            price.as_object_mut().unwrap().extend(flags.as_object().unwrap().clone());
            let transport = Arc::new(Transport {
                detail: json!({"skuId":"123","skuName":"x","saleUnit":"pack"}),
                price: json!([price]),
                requests: Mutex::new(vec![]),
            });
            let reader = ReadClient::new(transport.clone(), 2, 100, 5);
            let error = JdVopConnector::verify_line_price(&reader, &line("8")).await.unwrap_err();
            assert!(error.summary.contains("用户资格或促销限购核验"));
            assert_eq!(transport.requests.lock().unwrap().len(), 2);
        }
    }

    #[test]
    fn inventory_requires_spot_stock_and_never_accepts_transit_or_fractional_counts() {
        let request = CreateOrder {
            action: ActionKey { id: "create".into(), payload_hash: "hash".into() },
            merchant_order_no: "original".into(),
            lines: vec![line("8")],
            recipient: Recipient {
                name: "Buyer".into(),
                phone: "phone".into(),
                region: "region".into(),
                address: "road".into(),
                geocoded_address: None,
                supplier_address: None,
            },
            delivery_context: DeliveryContext { reference: "context".into(), supplier_address: None },
            delivery: DeliveryChoice {
                method: DeliveryMethod::Courier,
                shipping_fee: Amount::zero(),
                reference: "choice".into(),
            },
            approved_total: "80".parse().unwrap(),
        };
        let eligible = vec![serde_json::from_value(json!({"skuId":"123","canPurchase":true})).unwrap()];
        for (state, remain, expected) in [
            ("33", "8", true),
            ("33", "-1", true),
            ("33", "7", false),
            ("39", "8", false),
            ("40", "8", false),
            ("36", "8", false),
            ("33", "-0.5", false),
            ("33", "100.5", false),
        ] {
            let stock = vec![
                serde_json::from_value(json!({"skuId":"123","stockStateType":state,"remainNum":remain}))
                    .unwrap(),
            ];
            assert_eq!(
                verify_eligibility(&request, &eligible, &stock).is_ok(),
                expected,
                "state={state}, remain={remain}"
            );
        }
    }
}
