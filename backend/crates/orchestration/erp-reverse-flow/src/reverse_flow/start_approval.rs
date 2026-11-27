//! 客户退款提交启动：加载定义图、构造 `prepare_start` 输入并持久化运行事实。

mod authorization;
mod common;
mod customer_refund;
mod financial_access;
mod payment_reversal;
mod prepare;
mod purchase_return;
mod receipt_reversal;
mod reversal_submit;
mod sales_return;
mod supplier_refund;

pub(super) use authorization::{
    ensure_replay_authorized as ensure_return_start_replay_authorized, ensure_submit_permission,
};
pub(super) use common::ReverseStartInput;
pub(super) use customer_refund::{
    CustomerRefundStartPersistInput, build_customer_refund_start_input, load_start_receipt,
    persist_customer_refund_start, persist_runtime_writes,
};
pub(super) use financial_access::submit_permission;
pub(super) use payment_reversal::{
    PaymentReversalStartPersistInput, build_payment_reversal_start_input,
    load_payment_reversal_start_receipt, persist_payment_reversal_runtime, persist_payment_reversal_start,
};
pub(super) use prepare::{load_bound_definition_graph_with_executor, load_start_graph};
pub(super) use purchase_return::{
    PurchaseReturnStartPersistInput, build_purchase_return_start_input, load_purchase_return_start_receipt,
    persist_purchase_return_start,
};
pub(super) use receipt_reversal::{
    ReceiptReversalStartPersistInput, build_receipt_reversal_start_input,
    load_receipt_reversal_start_receipt, persist_receipt_reversal_runtime, persist_receipt_reversal_start,
};
pub(super) use reversal_submit::{ReversalSubmitReplayInput, reversal_result_read_error};
pub(super) use sales_return::{
    SalesReturnStartPersistInput, build_sales_return_start_input, load_sales_return_start_receipt,
    persist_sales_return_start,
};
pub(super) use supplier_refund::{
    SupplierRefundStartPersistInput, build_supplier_refund_start_input, load_supplier_refund_start_receipt,
    persist_supplier_refund_runtime, persist_supplier_refund_start,
};
