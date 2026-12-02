//! 商品与供给联合导入的输入 DTO；采购成本与公司销售参考价分开解释。

use erp_core::common::time::BusinessDate;
use erp_core::money::{Quantity, Rate, UnitPrice};
use erp_supply::dto::supplier_offering::{CreateSupplierOfferingRequest, SupplierOfferingTermsWrite};
use erp_supply::entity::supplier_offering::{AvailabilityStatus, OfferingSourceType};
use rust_decimal::Decimal;

use super::identity::stable_code;
use crate::errors::formatting::product_import as error_message;
use crate::{Error, Result};

const DROPSHIP_COST: &str = "J 列「供应商代发成本价（含税，元）」";
const BULK_COST: &str = "K 列「供应商集采成本价（含税，元）」";
const BULK_MINIMUM: &str = "L 列「供应商集采起订量」";
const INPUT_TAX: &str = "P 列「进项税率（%）」";

/// 当前导入行的供应商身份与已校验条款。
pub(super) struct SupplyImportInput {
    pub supplier_no: String,
    pub supplier_sku_code: String,
    pub terms: SupplierOfferingTermsWrite,
}

impl SupplyImportInput {
    // 从联合模板读取供应商采购条款；空起订量默认为 1，税率以百分数填写。
    pub(super) fn from_cells(cells: &[String], today: BusinessDate) -> Result<Self> {
        let cell = |index: usize| cells.get(index).map(|value| value.trim()).unwrap_or("");
        let missing = [
            (9, DROPSHIP_COST),
            (10, BULK_COST),
            (13, "N 列「供应商编号」"),
            (14, "O 列「供应商订货编码」"),
            (15, INPUT_TAX),
        ]
        .into_iter()
        .filter(|(index, _)| cell(*index).is_empty())
        .map(|(_, label)| format!("{label}不能为空"))
        .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Err(Error::ValidationError(missing.join("；")));
        }

        let dropship = parse_cost(cell(9), DROPSHIP_COST)?;
        let bulk = parse_cost(cell(10), BULK_COST)?;
        let minimum = if cell(11).is_empty() { "1" } else { cell(11) }.parse::<Quantity>().map_err(|_| {
            Error::ValidationError(error_message!(quantity_invalid, BULK_MINIMUM = BULK_MINIMUM))
        })?;
        if minimum.to_decimal() <= Decimal::ZERO {
            return Err(Error::ValidationError(error_message!(
                minimum_to_decimal_invalid,
                BULK_MINIMUM = BULK_MINIMUM
            )));
        }

        let percent = cell(15).trim_end_matches('%').trim().parse::<Decimal>().map_err(|_| {
            Error::ValidationError(error_message!(supply_input_invalid, INPUT_TAX = INPUT_TAX))
        })?;
        if percent < Decimal::ZERO || percent > Decimal::from(100) {
            return Err(Error::ValidationError(error_message!(percent_from_invalid, INPUT_TAX = INPUT_TAX)));
        }
        let rate = Rate::try_from(percent / Decimal::from(100))
            .map_err(|_| Error::ValidationError(error_message!(from_cells_invalid, INPUT_TAX = INPUT_TAX)))?;

        Ok(Self {
            supplier_no: cell(13).to_string(),
            supplier_sku_code: cell(14).to_string(),
            terms: SupplierOfferingTermsWrite::new(
                dropship.to_string(),
                bulk.to_string(),
                rate.to_string(),
                minimum.to_string(),
                today.to_string(),
            ),
        })
    }

    // 为目标 SKU 构造供给命令，999 仅作为首次创建的可供数量。
    pub(super) fn request(&self, supplier_id: &str, sku_id: &str) -> CreateSupplierOfferingRequest {
        CreateSupplierOfferingRequest {
            sku_id: sku_id.to_string(),
            supplier_id: supplier_id.to_string(),
            supplier_product_code: None,
            supplier_sku_code: self.supplier_sku_code.clone(),
            source_type: OfferingSourceType::Excel,
            source_connection_id: None,
            terms: self.terms.clone(),
            delivery_template_id: None,
            availability_status: AvailabilityStatus::Available,
            available_quantity: Some("999".into()),
            source_updated_at: None,
            source_revision_token: None,
            change_reason: "商品导入建立供应商供给".into(),
            idempotency_key: stable_code("IMPORT-SUPPLY", &[supplier_id, &self.supplier_sku_code, sku_id]),
        }
    }
}

fn parse_cost(value: &str, label: &str) -> Result<UnitPrice> {
    let price = value
        .parse::<UnitPrice>()
        .map_err(|_| Error::ValidationError(error_message!(amount_invalid, label = label)))?;
    if price.to_decimal() < Decimal::ZERO {
        return Err(Error::ValidationError(error_message!(price_to_decimal_invalid, label = label)));
    }
    Ok(price)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells() -> Vec<String> {
        let mut cells = vec![String::new(); 16];
        cells[9] = "31.1234".into();
        cells[10] = "29.50".into();
        cells[13] = "SUP-001".into();
        cells[14] = "RICE-5KG".into();
        cells[15] = "13".into();
        cells
    }

    #[test]
    fn supplier_prices_tax_and_initial_quantity_are_explicit() {
        let input = SupplyImportInput::from_cells(&cells(), "2026-10-26".parse().unwrap()).unwrap();
        let request = input.request("supplier-1", "sku-1");
        assert_eq!(request.terms.dropship_supply_price_gross, "31.1234");
        assert_eq!(
            request.terms.bulk_supply_price_gross.as_deref().unwrap().parse::<Decimal>().unwrap(),
            Decimal::new(295, 1)
        );
        assert_eq!(request.terms.input_tax_rate, "0.13");
        assert_eq!(request.terms.bulk_minimum_order_quantity.as_deref().unwrap(), "1");
        assert_eq!(request.available_quantity.as_deref(), Some("999"));
        assert_eq!(request.availability_status, AvailabilityStatus::Available);
        assert_eq!(request.source_type, OfferingSourceType::Excel);
        assert_eq!(request.terms.valid_from, "2026-10-26");
        assert!(request.terms.valid_to.is_none());
        assert!(request.delivery_template_id.is_none());
    }

    #[test]
    fn missing_identity_prices_tax_and_invalid_quantities_fail() {
        for (index, value, expected) in [
            (13, "", "N 列「供应商编号」不能为空"),
            (14, "", "O 列「供应商订货编码」不能为空"),
            (9, " ", "J 列「供应商代发成本价（含税，元）」不能为空"),
            (10, "", "K 列「供应商集采成本价（含税，元）」不能为空"),
            (15, "", "P 列「进项税率（%）」不能为空"),
            (9, "-1", "J 列「供应商代发成本价（含税，元）」不能为负数"),
            (10, "1.00001", "K 列「供应商集采成本价（含税，元）」须填写有效金额，最多保留 4 位小数"),
            (11, "0", "L 列「供应商集采起订量」必须大于 0"),
            (11, "-1", "L 列「供应商集采起订量」必须大于 0"),
            (11, "无效输入", "L 列「供应商集采起订量」须填写有效数量，最多保留 6 位小数"),
            (15, "101", "P 列「进项税率（%）」须在 0 到 100 之间"),
            (15, "-1", "P 列「进项税率（%）」须在 0 到 100 之间"),
            (15, "bad", "P 列「进项税率（%）」须填写 0 到 100 之间的数字，如 13 表示 13%"),
            (15, "0.00001", "P 列「进项税率（%）」最多保留 4 位小数"),
        ] {
            let mut row = cells();
            row[index] = value.into();
            assert!(
                matches!(
                    SupplyImportInput::from_cells(&row, "2026-10-26".parse().unwrap()),
                    Err(Error::ValidationError(message)) if message == expected
                ),
                "{index}: {value}"
            );
        }
    }
}
