//! 已接入的模块级 API 集成测试注册汇总。

pub mod access_control;
mod audit_history;
mod baseline;
mod commerce;
pub mod csv_http;
mod file_asset;
mod finance;
mod fulfillment;
mod identity;
mod integration_history;
mod inventory;
mod linked_returns;
mod master;
mod operations_input;
mod platform_state;
mod purchase_returns;
mod return_payments;
mod sales_returns;
mod supplier;
mod supplier_returns;
mod warehouse;

use std::sync::LazyLock;

use crate::spec::RegisteredCase;

pub static ALL_REGISTERED: LazyLock<Vec<RegisteredCase>> = LazyLock::new(|| {
    let mut cases = Vec::new();
    cases.extend(access_control::cases());
    cases.extend(audit_history::cases());
    cases.extend(baseline::cases());
    cases.extend(commerce::cases());
    cases.extend(file_asset::cases());
    cases.extend(finance::cases());
    cases.extend(fulfillment::cases());
    cases.extend(identity::cases());
    cases.extend(integration_history::cases());
    cases.extend(inventory::cases());
    cases.extend(linked_returns::cases());
    cases.extend(master::cases());
    cases.extend(operations_input::cases());
    cases.extend(platform_state::cases());
    cases.extend(purchase_returns::cases());
    cases.extend(return_payments::cases());
    cases.extend(sales_returns::cases());
    cases.extend(supplier::cases());
    cases.extend(supplier_returns::cases());
    cases.extend(warehouse::cases());
    cases
});
