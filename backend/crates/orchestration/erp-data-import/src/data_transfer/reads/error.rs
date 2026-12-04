use erp_query_error::Error;

pub(super) fn payment_lookup(error: erp_finance_posting::Error) -> Error {
    match error {
        erp_finance_posting::Error::Internal(payload) => Error::Internal(payload),
        erp_finance_posting::Error::NotFound(payload) => Error::NotFound(payload),
        erp_finance_posting::Error::ValidationError(payload) => Error::ValidationError(payload),
        erp_finance_posting::Error::InvalidInput(payload) => Error::InvalidInput(payload),
        erp_finance_posting::Error::BusinessLogicError(payload) => Error::BusinessLogicError(payload),
        erp_finance_posting::Error::ConflictError(payload) => Error::ConflictError(payload),
        erp_finance_posting::Error::ReceiptDuplicate(payload) => Error::ReceiptDuplicate(payload),
        erp_finance_posting::Error::TransientTransaction(payload) => Error::TransientTransaction(payload),
        erp_finance_posting::Error::Forbidden(payload) => Error::Forbidden(payload),
        erp_finance_posting::Error::Unauthenticated(payload) => Error::Unauthenticated(payload),
        erp_finance_posting::Error::Logic(payload) => Error::Logic(payload),
        erp_finance_posting::Error::Rbac(payload) => Error::Rbac(payload),
        erp_finance_posting::Error::OutcomeUnknown(payload) => Error::OutcomeUnknown(payload),
        erp_finance_posting::Error::CommittedResultUnavailable(payload) => Error::ConflictError(payload),
        erp_finance_posting::Error::RepositoryError(payload) => Error::RepositoryError(payload),
        erp_finance_posting::Error::Coded(payload) => Error::Coded(payload),
    }
}

pub(super) fn invalid_workbench_filters() -> Error {
    Error::ValidationError("工作台筛选条件格式不正确".into())
}

pub(super) fn linked_invoice_request_changed() -> Error {
    Error::ConflictError("开票申请关联已变化，请重新导出".into())
}

pub(super) fn export_payment_queue_required() -> Error {
    Error::ValidationError("请在待我处理的采购付款任务队列导出".into())
}

pub(super) fn payment_request_changed(request_no: &str) -> Error {
    Error::ConflictError(format!("{request_no} 已变化或当前不可付款，请刷新列表后重试"))
}

pub(super) fn payment_destination_missing(request_no: &str) -> Error {
    Error::ConflictError(format!("{request_no} 缺少收款账户信息，请刷新后重试"))
}

pub(super) fn payment_sum_out_of_range() -> Error {
    Error::ConflictError("付款金额汇总超出范围".into())
}

pub(super) fn invalid_task_query() -> Error {
    Error::ValidationError("任务查询条件格式无效".into())
}

pub(super) fn task_query_encoding_failed() -> Error {
    Error::Internal("任务查询结果无法编码".into())
}

pub(super) fn task_scope_required() -> Error {
    Error::ValidationError("此任务须按原权限范围读取，请重新进入任务".into())
}

pub(super) fn task_not_list_query() -> Error {
    Error::ValidationError("此任务不是列表查询".into())
}

pub(super) fn task_not_business_report() -> Error {
    Error::ValidationError("此任务不是经营报表".into())
}

pub(super) fn product_pool_task_scope_required() -> Error {
    Error::ValidationError("商品池任务须按原权限范围读取，请重新进入任务".into())
}

pub(super) fn unknown_master_data_directory() -> Error {
    Error::ValidationError("未知的主数据目录".into())
}

pub(super) fn unknown_funds_view() -> Error {
    Error::ValidationError("未知的往来视图".into())
}

pub(super) fn task_scope_pagination_unsupported() -> Error {
    Error::ValidationError("此任务不支持按原权限范围分页查询".into())
}

pub(super) fn payment_task_id_missing() -> Error {
    Error::Internal("付款任务编号缺失".into())
}

pub(super) fn payment_request_id_missing() -> Error {
    Error::Internal("付款申请编号缺失".into())
}

pub(super) fn payment_task_submission_version_missing() -> Error {
    Error::Internal("付款任务提交版本缺失".into())
}

pub(super) fn payment_task_version_missing() -> Error {
    Error::Internal("付款任务版本缺失".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_payment_without_a_view_remains_an_export_conflict() {
        let source = erp_finance_posting::Error::CommittedResultUnavailable("当前资料不可读取".into());
        assert!(
            matches!(payment_lookup(source), Error::ConflictError(detail) if detail == "当前资料不可读取")
        );
    }
}
