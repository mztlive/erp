//! 按已读取的回款、付款和分录装配往来方显示。
use std::collections::HashMap;

use erp_finance::entity::payable::{PayableAccount, PayableEntry, SupplierPayment};
use erp_finance::entity::receivable::{CustomerReceipt, ReceivableAccount, ReceivableEntry};
// 组装资金工作项授权事实时，将已读来源投影成命令名称；缺名称或账户的来源不入 map。
//
// 调用参数：
// * `receipts` - 已读客户回款。
// * `party_names` - 主体 ID 到法定名称。
//
// 返回回款 ID 到名称。主体没有名称的回款被丢弃。
pub(in crate::workbench) fn receipt_counterparties(
    receipts: &[CustomerReceipt],
    party_names: &HashMap<String, String>,
) -> HashMap<String, String> {
    receipts
        .iter()
        .filter_map(|receipt| {
            party_names
                .get(&receipt.counterparty_party_id.to_string())
                .cloned()
                .map(|name| (receipt.base.id.clone(), name))
        })
        .collect()
}

// 组装资金工作项授权事实时，将已读来源投影成命令名称；缺名称或账户的来源不入 map。
//
// 调用参数：
// * `entries` - 已读应收分录。
// * `accounts` - 应收账户 ID 到账户。
// * `party_names` - 主体 ID 到法定名称。
//
// 返回分录 ID 到名称。账户或主体名称缺失的分录被丢弃。
pub(in crate::workbench) fn receivable_entry_counterparties(
    entries: &[ReceivableEntry],
    accounts: &HashMap<String, ReceivableAccount>,
    party_names: &HashMap<String, String>,
) -> HashMap<String, String> {
    entries
        .iter()
        .filter_map(|entry| {
            let account = accounts.get(&entry.receivable_account_id.to_string())?;
            party_names
                .get(&account.counterparty_party_id.to_string())
                .cloned()
                .map(|name| (entry.base.id.clone(), name))
        })
        .collect()
}

// 组装资金工作项授权事实时，将已读来源投影成命令名称；缺名称或账户的来源不入 map。
//
// 调用参数：
// * `payments` - 已读供应商付款。
// * `supplier_names` - 供应商 ID 到显示名。
//
// 返回付款 ID 到名称。没有显示名的付款被丢弃。
pub(in crate::workbench) fn payment_counterparties(
    payments: &[SupplierPayment],
    supplier_names: &HashMap<String, String>,
) -> HashMap<String, String> {
    payments
        .iter()
        .filter_map(|payment| {
            supplier_names
                .get(&payment.supplier_id.to_string())
                .cloned()
                .map(|name| (payment.base.id.clone(), name))
        })
        .collect()
}

// 组装资金工作项授权事实时，将已读来源投影成命令名称；缺名称或账户的来源不入 map。
//
// 调用参数：
// * `entries` - 已读应付分录。
// * `accounts` - 应付账户 ID 到账户。
// * `supplier_names` - 供应商 ID 到显示名。
//
// 返回分录 ID 到名称。账户或供应商名称缺失的分录被丢弃。
pub(in crate::workbench) fn payable_entry_counterparties(
    entries: &[PayableEntry],
    accounts: &HashMap<String, PayableAccount>,
    supplier_names: &HashMap<String, String>,
) -> HashMap<String, String> {
    entries
        .iter()
        .filter_map(|entry| {
            let account = accounts.get(&entry.payable_account_id.to_string())?;
            supplier_names
                .get(&account.supplier_id.to_string())
                .cloned()
                .map(|name| (entry.base.id.clone(), name))
        })
        .collect()
}
