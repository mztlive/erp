use super::Error;

impl Error {
    pub(crate) fn approval_document_missing() -> Self {
        Self::ValidationError("审批单据不存在".into())
    }

    pub(crate) fn approval_document_summary_missing() -> Self {
        Self::ValidationError("审批单据摘要缺失".into())
    }

    pub(crate) fn approval_list_due_filter_unsupported() -> Self {
        Self::ValidationError("审批列表不支持截止快捷条件".into())
    }

    pub(crate) fn approval_list_page_number_invalid() -> Self {
        Self::ValidationError("页码必须大于0".into())
    }

    pub(crate) fn approval_list_requires_submission_time() -> Self {
        Self::ValidationError("审批列表只支持按提交时间筛选".into())
    }

    pub(crate) fn approval_material_binding_missing() -> Self {
        Self::ConflictError("审批材料缺少匹配的业务单据注册".into())
    }

    pub(crate) fn approval_material_file_limit() -> Self {
        Self::ValidationError("审批材料最多 100 个文件".into())
    }

    pub(crate) fn approval_material_file_missing() -> Self {
        Self::ConflictError("审批材料引用的文件不存在或已删除".into())
    }

    pub(crate) fn approval_sales_source_mismatch() -> Self {
        Self::ConflictError("本次审批与销售来源不一致".into())
    }

    pub(crate) fn approval_source_sales_revision_mismatch() -> Self {
        Self::ConflictError("审批来源销售版本不匹配，请核对资料".into())
    }

    pub(crate) fn approval_source_sales_revision_missing() -> Self {
        Self::ConflictError("审批来源销售版本缺失，请核对资料".into())
    }

    pub(crate) fn approval_subject_not_invoice_request() -> Self {
        Self::ValidationError("当前审批不是开票申请".into())
    }

    pub(crate) fn approval_submitter_inactive() -> Self {
        Self::Forbidden("审批材料原提交账号不存在或已失效".into())
    }

    pub(crate) fn approval_summary_unsupported() -> Self {
        Self::ValidationError("此类单据不支持查看审批摘要，请从原单据查看处理进度".into())
    }

    pub(crate) fn bound_receivable_missing() -> Self {
        Self::ConflictError("申请绑定的应收不存在".into())
    }

    pub(crate) fn fulfillment_due_timezone_invalid() -> Self {
        Self::ValidationError("履约到期按北京时间计算，请切换为北京时间后重新查询".into())
    }

    pub(crate) fn fulfillment_operation_type_invalid() -> Self {
        Self::ValidationError("请选择采购到货入库、仓库发货、供应商直发、电子交付或线下服务履约".into())
    }

    pub(crate) fn fulfillment_operation_type_required() -> Self {
        Self::ValidationError("请选择至少一种履约作业类型，或清空筛选查看全部".into())
    }

    pub(crate) fn fulfillment_queue_operation_unregistered() -> Self {
        Self::Internal("履约队列返回未注册作业类型".into())
    }

    pub(crate) fn fulfillment_queue_page_limit() -> Self {
        Self::ValidationError("履约队列页码过大，请缩小筛选范围后从第一页查询".into())
    }

    pub(crate) fn fulfillment_queue_prerequisite_unregistered() -> Self {
        Self::Internal("履约队列返回未注册先决条件状态".into())
    }

    pub(crate) fn invoice_request_receivable_mismatch() -> Self {
        Self::ConflictError("开票申请与应收来源不一致，请联系管理员核对".into())
    }

    pub(crate) fn invoice_request_receivable_missing() -> Self {
        Self::ConflictError("开票申请应收不存在".into())
    }

    pub(crate) fn invoice_request_sales_order_mismatch() -> Self {
        Self::ConflictError("开票申请来源销售单不存在或客户不一致".into())
    }

    pub(crate) fn locked_contract_approval_material_forbidden() -> Self {
        Self::Forbidden("无权将锁定合同作为销售审批材料".into())
    }

    pub(crate) fn payment_approval_submission_mismatch() -> Self {
        Self::ConflictError("付款申请提交资料与本次审批记录不一致，请联系经办人核对".into())
    }

    pub(crate) fn payment_frozen_source_owner_mismatch() -> Self {
        Self::ConflictError("付款申请冻结销售来源或付款主体不一致".into())
    }

    pub(crate) fn payment_sales_preview_lines_missing() -> Self {
        Self::ConflictError("付款申请销售预览缺少完整明细".into())
    }

    pub(crate) fn payment_sales_preview_number_missing() -> Self {
        Self::ConflictError("付款申请销售预览缺少单号".into())
    }

    pub(crate) fn payment_sales_preview_revision_missing() -> Self {
        Self::ConflictError("付款申请销售预览缺少正式版本".into())
    }

    pub(crate) fn payment_source_allowed_files_mismatch() -> Self {
        Self::ConflictError("付款申请来源允许文件与正式销售材料不一致".into())
    }

    pub(crate) fn purchase_approval_current_submission_missing() -> Self {
        Self::ConflictError("采购审批缺少当前正式提交".into())
    }

    pub(crate) fn purchase_approval_exact_submission_missing() -> Self {
        Self::ConflictError("采购审批精确提交不存在".into())
    }

    pub(crate) fn purchase_approval_formal_submission_invalid() -> Self {
        Self::ConflictError("采购审批正式提交已失效".into())
    }

    pub(crate) fn purchase_approval_frozen_revision_mismatch() -> Self {
        Self::ConflictError("采购审批提交与冻结版本不匹配".into())
    }

    pub(crate) fn purchase_approval_source_order_missing() -> Self {
        Self::ConflictError("采购审批来源采购单不存在".into())
    }

    pub(crate) fn purchase_approval_source_revision_changed() -> Self {
        Self::ConflictError("采购审批来源版本已变化".into())
    }

    pub(crate) fn purchase_sales_order_missing_conflict() -> Self {
        Self::ConflictError("采购来源销售单不存在".into())
    }

    pub(crate) fn purchase_submission_sales_revision_line_missing() -> Self {
        Self::ConflictError("采购提交引用的销售版本行不存在".into())
    }

    pub(crate) fn purchase_submission_sales_revision_mismatch() -> Self {
        Self::ConflictError("采购提交关联了其他销售单版本".into())
    }

    pub(crate) fn purchase_submission_source_line_mismatch() -> Self {
        Self::ConflictError("采购提交与销售来源行不匹配".into())
    }

    pub(crate) fn sales_approval_exact_submission_missing() -> Self {
        Self::ConflictError("销售审批精确提交不存在".into())
    }

    pub(crate) fn sales_approval_locked_contract_pdf_missing() -> Self {
        Self::ConflictError("销售审批锁定合同 PDF 不存在".into())
    }

    pub(crate) fn sales_change_approval_submission_missing() -> Self {
        Self::ConflictError("销售变更审批精确提交不存在".into())
    }

    pub(crate) fn sales_line_quantity_limit() -> Self {
        Self::ConflictError("销售明细数量超限".into())
    }

    pub(crate) fn sales_revision_attachment_not_found() -> Self {
        Self::NotFound("当前销售版本未关联此附件".into())
    }

    pub(crate) fn sales_revision_changed() -> Self {
        Self::ConflictError("销售版本已变更，请刷新后重新打开资料".into())
    }

    pub(crate) fn sales_revision_lines_incomplete() -> Self {
        Self::ConflictError("销售版本明细不完整，请核对来源资料".into())
    }

    pub(crate) fn source_sales_effective_revision_missing() -> Self {
        Self::ConflictError("来源销售单没有生效版本".into())
    }

    pub(crate) fn source_sales_line_count_limit() -> Self {
        Self::ValidationError("来源销售明细数量超出允许范围".into())
    }

    pub(crate) fn source_sales_revision_mismatch() -> Self {
        Self::ConflictError("来源销售版本不匹配".into())
    }

    pub(crate) fn supplier_request_identity_ambiguous() -> Self {
        Self::Internal("供应商申请身份重复，无法证明任务来源".into())
    }

    pub(crate) fn work_item_link_target_limit() -> Self {
        Self::ValidationError("任务关联对象最多1000个".into())
    }

    pub(crate) fn work_item_link_target_missing() -> Self {
        Self::ConflictError("任务链路引用的业务对象不存在或已删除".into())
    }

    pub(crate) fn workbench_request_missing_or_resubmitted() -> Self {
        Self::ConflictError("申请不存在或已重新提交，请刷新工作台".into())
    }
}
