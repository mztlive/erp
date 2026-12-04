pub(crate) mod queue;
pub(crate) mod search;

use crate::Error;

pub(crate) fn approval_document_missing() -> Error {
    Error::ValidationError("审批单据不存在".into())
}

pub(crate) fn approval_document_summary_missing() -> Error {
    Error::ValidationError("审批单据摘要缺失".into())
}

pub(crate) fn approval_purchase_submission_missing() -> Error {
    Error::ConflictError("本次审批对应的采购提交不存在".into())
}

pub(crate) fn approval_sales_source_mismatch() -> Error {
    Error::ConflictError("本次审批与销售来源不一致".into())
}

pub(crate) fn approval_sales_submission_missing() -> Error {
    Error::ConflictError("本次审批对应的销售提交不存在，请联系管理员核对".into())
}

pub(crate) fn approval_subject_not_invoice_request() -> Error {
    Error::ValidationError("当前审批不是开票申请".into())
}

pub(crate) fn approval_summary_unsupported() -> Error {
    Error::ValidationError("此类单据不支持查看审批摘要，请从原单据查看处理进度".into())
}

pub(crate) fn bound_receivable_missing() -> Error {
    Error::ConflictError("申请绑定的应收不存在".into())
}

pub(crate) fn invoice_request_receivable_mismatch() -> Error {
    Error::ConflictError("开票申请与应收来源不一致，请联系管理员核对".into())
}

pub(crate) fn invoice_request_receivable_missing() -> Error {
    Error::ConflictError("开票申请应收不存在".into())
}

pub(crate) fn invoice_request_sales_order_mismatch() -> Error {
    Error::ConflictError("开票申请来源销售单不存在或客户不一致".into())
}

pub(crate) fn payment_sales_preview_lines_missing() -> Error {
    Error::ConflictError("付款申请销售预览缺少完整明细".into())
}

pub(crate) fn payment_sales_preview_number_missing() -> Error {
    Error::ConflictError("付款申请销售预览缺少单号".into())
}

pub(crate) fn payment_sales_preview_revision_missing() -> Error {
    Error::ConflictError("付款申请销售预览缺少正式版本".into())
}

pub(crate) fn purchase_sales_order_missing_conflict() -> Error {
    Error::ConflictError("采购来源销售单不存在".into())
}

pub(crate) fn purchase_sales_revision_snapshot_mismatch() -> Error {
    Error::ConflictError("采购关联的销售资料与审批提交时不一致，请核对原销售单和提交资料".into())
}

pub(crate) fn purchase_submission_approval_mismatch() -> Error {
    Error::ConflictError("采购提交与本次审批资料不一致".into())
}

pub(crate) fn purchase_submission_frozen_source_line_mismatch() -> Error {
    Error::ConflictError("采购提交与冻结销售来源行不匹配".into())
}

pub(crate) fn purchase_submission_sales_revision_line_missing() -> Error {
    Error::ConflictError("采购提交引用的销售版本行不存在".into())
}

pub(crate) fn purchase_submission_sales_revision_mismatch() -> Error {
    Error::ConflictError("采购提交关联了其他销售单版本".into())
}

pub(crate) fn purchase_submission_source_line_mismatch() -> Error {
    Error::ConflictError("采购提交与销售来源行不匹配".into())
}

pub(crate) fn rating_approval_purchase_submission_missing() -> Error {
    Error::ConflictError("本次审批对应的采购提交不存在，无法核对供应商评估".into())
}

pub(crate) fn rating_approval_source_mismatch() -> Error {
    Error::ConflictError("供应商评估来源与本次采购审批不一致".into())
}

pub(crate) fn rating_purchase_submission_mismatch() -> Error {
    Error::ConflictError("供应商评估与采购提交不一致".into())
}

pub(crate) fn sales_line_quantity_limit() -> Error {
    Error::ConflictError("销售明细数量超限".into())
}

pub(crate) fn sales_revision_attachment_not_found() -> Error {
    Error::NotFound("当前销售版本未关联此附件".into())
}

pub(crate) fn sales_revision_changed() -> Error {
    Error::ConflictError("销售版本已变更，请刷新后重新打开资料".into())
}

pub(crate) fn sales_revision_lines_incomplete() -> Error {
    Error::ConflictError("销售版本明细不完整，请核对来源资料".into())
}

pub(crate) fn sales_submission_approval_mismatch() -> Error {
    Error::ConflictError("销售提交与本次审批资料不一致，请联系管理员核对".into())
}

pub(crate) fn sales_submission_line_limit() -> Error {
    Error::ConflictError("销售提交行数超出范围".into())
}

pub(crate) fn source_sales_deal_lines_incomplete() -> Error {
    Error::ConflictError("来源销售成交明细不完整".into())
}

pub(crate) fn source_sales_effective_revision_missing() -> Error {
    Error::ConflictError("来源销售单没有生效版本".into())
}

pub(crate) fn source_sales_line_count_limit() -> Error {
    Error::ValidationError("来源销售明细数量超出允许范围".into())
}

pub(crate) fn source_sales_line_price_missing() -> Error {
    Error::ConflictError("来源销售版本明细缺少成交价".into())
}

pub(crate) fn source_sales_revision_approval_mismatch() -> Error {
    Error::ConflictError("来源销售版本与本次审批资料不一致".into())
}

pub(crate) fn source_sales_revision_mismatch() -> Error {
    Error::ConflictError("来源销售版本不匹配".into())
}

pub(crate) fn source_sales_revision_missing() -> Error {
    Error::ConflictError("来源销售版本不存在".into())
}

pub(crate) fn supplier_request_identity_ambiguous() -> Error {
    Error::Internal("供应商申请身份重复，无法证明任务来源".into())
}

pub(crate) fn work_item_link_target_limit() -> Error {
    Error::ValidationError("任务关联对象最多1000个".into())
}

pub(crate) fn work_item_link_target_missing() -> Error {
    Error::ConflictError("任务链路引用的业务对象不存在或已删除".into())
}

pub(crate) fn workbench_request_missing_or_resubmitted() -> Error {
    Error::ConflictError("申请不存在或已重新提交，请刷新工作台".into())
}
