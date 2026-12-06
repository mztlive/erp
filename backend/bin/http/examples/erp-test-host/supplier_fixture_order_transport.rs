//! Deterministic responses at the Dangaoshushu transport boundary for approved purchasing orders.

use super::*;
use std::{collections::BTreeMap, sync::Mutex};

#[derive(Default)]
pub(super) struct Orders {
    pub(super) calls: AtomicUsize,
    pub(super) queries: AtomicUsize,
    orders: Mutex<BTreeMap<String, Order>>,
    pub(super) options: Mutex<Options>,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    actual_amount_cents: Option<usize>,
    lose_create_reply: bool,
    shipped: bool,
}

struct Order {
    external_id: String,
    amount_cents: usize,
    invisible_once: bool,
    paid: bool,
}

fn failure(class: SupplierFailureClass, code: &str) -> ConnectorError {
    ConnectorError {
        class,
        code: code.into(),
        summary: "隔离供应商订单测试传输返回指定结果".into(),
        retry_after: None,
    }
}

fn money(cents: usize) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

impl Orders {
    pub(super) fn response(&self, request: &VendorRequest) -> Option<ConnectorResult<Value>> {
        match request {
            VendorRequest::Form { path: "/dsapi/addr/oprate_addr", .. } => {
                Some(Ok(json!({"city_id":"2","user_id":"erp-it-dgss-user","id":"it-verified-address"})))
            },
            VendorRequest::Multipart { path: "/dsapi/order/get_distribution_rules", .. } => Some(Ok(json!({
                "is_distribution":"1","can_take":"0","can_ship":"0","can_same":"1",
                "validate_same_row":{"delivery_amount":"0.00"},"delivery_text":"快递配送"
            }))),
            VendorRequest::Multipart { path: "/dsapi/order/submit_order", parameters, .. } => {
                Some(self.create(parameters))
            },
            VendorRequest::Read { path: "/dsapi/order/order_details", parameters } => {
                Some(self.lookup(parameters))
            },
            VendorRequest::Json { path: "/dsapi/order/order_pay_result", payload } => Some(self.pay(payload)),
            _ => None,
        }
    }

    fn create(&self, parameters: &[(String, String)]) -> ConnectorResult<Value> {
        let invalid = || failure(SupplierFailureClass::BusinessRejected, "IT_ORDER_PAYLOAD");
        let (_, data) = parameters.iter().find(|(key, _)| key == "order_data").ok_or_else(invalid)?;
        let body: Value = serde_json::from_str(data).map_err(|_| invalid())?;
        let merchant = body["out_order_no"].as_str().ok_or_else(invalid)?;
        let quantity =
            body["quantitys"].as_str().ok_or_else(invalid)?.parse::<usize>().map_err(|_| invalid())?;
        let options = *self.options.lock().unwrap_or_else(|error| error.into_inner());
        let mut orders = self.orders.lock().unwrap_or_else(|error| error.into_inner());
        self.calls.fetch_add(1, Ordering::Relaxed);
        if orders.contains_key(merchant) {
            return Err(failure(SupplierFailureClass::BusinessRejected, "IT_ORDER_WRITE_REPEATED"));
        }
        let external_id = format!("it-upstream-{merchant}");
        let amount_cents = options.actual_amount_cents.unwrap_or(quantity * 100);
        orders.insert(
            merchant.into(),
            Order {
                external_id: external_id.clone(),
                amount_cents,
                invisible_once: options.lose_create_reply,
                paid: false,
            },
        );
        if options.lose_create_reply {
            return Err(failure(SupplierFailureClass::ResultUnknown, "IT_ORDER_RESPONSE_LOST"));
        }
        Ok(json!({"order":{"order_no":external_id,"final_amount":money(amount_cents),"pay_status":"0"}}))
    }

    fn lookup(&self, parameters: &[(String, String)]) -> ConnectorResult<Value> {
        self.queries.fetch_add(1, Ordering::Relaxed);
        let options = *self.options.lock().unwrap_or_else(|error| error.into_inner());
        let mut orders = self.orders.lock().unwrap_or_else(|error| error.into_inner());
        let actual = parameters.iter().find(|(name, _)| matches!(name.as_str(), "out_order_no" | "order_no"));
        let Some((name, value)) = actual else { return Ok(Value::Null) };
        let found = if name == "out_order_no" {
            orders.get_key_value(value).map(|(merchant, _)| merchant.clone())
        } else {
            orders.iter().find(|(_, order)| order.external_id == *value).map(|(merchant, _)| merchant.clone())
        };
        let Some(merchant) = found else { return Ok(Value::Null) };
        let order = orders.get_mut(&merchant).expect("isolation map owns the found order");
        if std::mem::take(&mut order.invisible_once) {
            return Ok(Value::Null);
        }
        let status = if options.shipped { "2" } else { "1" };
        let mut data = json!({"channel_no":CHANNEL,"order_no":order.external_id,
            "out_order_no":merchant,"status":status,"final_amount":money(order.amount_cents),
            "pay_status":if order.paid {"1"} else {"0"}});
        if options.shipped {
            data["ship_type"] = json!("same");
            data["express_no"] = json!("IT-TRACK-01");
            data["express_cp"] = json!("测试快递");
        }
        Ok(data)
    }

    fn pay(&self, payload: &Value) -> ConnectorResult<Value> {
        let mut orders = self.orders.lock().unwrap_or_else(|error| error.into_inner());
        let merchant = payload["out_order_sn"].as_str().unwrap_or_default();
        let Some(order) = orders.get_mut(merchant) else {
            return Err(failure(SupplierFailureClass::BusinessRejected, "IT_ORDER_UNKNOWN"));
        };
        if payload["order_sn"] != order.external_id || payload["order_price"] != money(order.amount_cents) {
            return Err(failure(SupplierFailureClass::BusinessRejected, "IT_PAYMENT_PAYLOAD"));
        }
        order.paid = true;
        Ok(json!("支付成功"))
    }
}
