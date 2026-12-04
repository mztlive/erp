use crate::Error;

pub(crate) fn amount_exceeded() -> Error {
    Error::BusinessLogicError("红冲金额超过已收票进度".into())
}

pub(crate) const AMOUNT_INVOICING_DISALLOWED: &str = "净已开金额不得超过可开票总额";
pub(crate) fn amount_invoicing_exceeded() -> Error {
    Error::BusinessLogicError("红冲金额超过已开票进度".into())
}

pub(crate) const AMOUNT_MUST_BE_POSITIVE: &str = "回款金额必须为正数";
pub(crate) const AMOUNT_OVERFLOW: &str = "票款金额合计溢出";
pub(crate) const AMOUNT_TAX_AMOUNT_REQUIRED: &str = "分配含税金额必须等于不含税金额加税额";
pub(crate) const APPLY_SALES_RETURN_REDUCTION_SALES_RETURN_AMOUNT_MUST_BE_POSITIVE: &str =
    "销售退货红字冲减金额必须大于零";
pub(crate) const APPROVAL_FACTS_WRITE_OFF_OVERFLOW: &str = "回款核销分配行数溢出";
pub(crate) const APPROVAL_REVISION_INVALID: &str = "审批版本已达上限";
pub(crate) const APPROVAL_SUBMISSION_REVISION_OVERFLOW: &str = "审批提交版本溢出";
pub(crate) const ATTACHMENT_TAX_AMOUNT_UNSUPPORTED: &str = "附件登记未采集票面税额，不支持该操作";
pub(crate) const CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的客户回款单可以撤回审批";
pub(crate) const CLOSE_REQUIRES_ELIGIBLE_STATE: &str = "只有待开票状态的开票申请可以关闭";
pub(crate) fn customer_not_found() -> Error {
    Error::NotFound("原客户回款不存在".into())
}

pub(crate) const CUSTOMER_ORGANIZATION_MISSING: &str = "客户回款单缺少往来主体，无法冻结责任组织";
pub(crate) const CUSTOMER_SUBMISSION_INVALID: &str = "客户回款单已经提交或启动过审批";
pub(crate) const CUSTOMER_WRITE_OFF_UNAVAILABLE: &str = "客户回款单没有核销分配，无法启动审批";
pub(crate) fn draft_current_revision_required() -> Error {
    Error::ValidationError("已有草稿必须提供原单与当前版本".into())
}

pub(crate) const ENSURE_DRAFT_EDITABLE_REQUIRES_DRAFT: &str = "只有草稿或已驳回回款可以修改";
pub(crate) const EVIDENCE_ALLOCATION_REQUIRES_ELIGIBLE_STATE: &str = "只有附件销项登记可以按批准金额分配";
pub(crate) const FROM_EVIDENCE_INVOICING_AMOUNT_INVALID: &str = "本次申请没有剩余可开票金额";
pub(crate) fn insert_receivable_not_found() -> Error {
    Error::NotFound("应收子账不存在".into())
}

pub(crate) const INVOICE_AMOUNT_DISALLOWED: &str = "发票金额不得为负";
pub(crate) const INVOICE_ATTACHMENT_INVALID: &str = "只有销项发票支持附件红票登记";
pub(crate) const INVOICE_DISALLOWED: &str = "蓝票不得引用原发票";
pub(crate) const INVOICE_INVALID: &str = "已登记或已红冲的发票不可编辑";
pub(crate) const INVOICE_KIND_INVALID: &str = "红票本身不被再次红冲";
pub(crate) fn invoice_not_found() -> Error {
    Error::NotFound("发票不存在".into())
}

pub(crate) const INVOICE_REQUIRED: &str = "发票号码不能为空";
pub(crate) const INVOICE_TAX_AMOUNT_BLOCKED: &str = "销项发票分配税额数据不完整";
pub(crate) const INVOICE_TOO_LONG: &str = "发票号码过长";
pub(crate) const INVOICING_AMOUNT_EXCEEDED: &str = "本次开票金额超过申请剩余批准金额";
pub(crate) const INVOICING_AMOUNT_INVALID: &str = "可申请开票金额不足，请刷新后调整申请金额";
pub(crate) const INVOICING_APPROVAL_INVALID: &str = "开票申请不在审批中";
pub(crate) fn invoicing_blocked() -> Error {
    Error::BusinessLogicError("子账剩余可开票额度不足，开票被拒绝".into())
}

pub(crate) const INVOICING_CHANGED: &str = "开票申请额度已变化，请刷新后重新核对";
pub(crate) const INVOICING_CLOSE_INVALID: &str = "开票申请没有可关闭的剩余额度";
pub(crate) const INVOICING_INVALID: &str = "开票申请尚未批准或已完成";
pub(crate) const INVOICING_LINE_AMOUNT_MUST_BE_POSITIVE: &str = "开票明细金额舍入到分后必须大于零";
pub(crate) const INVOICING_LINE_AMOUNT_OUT_OF_RANGE: &str = "开票明细金额超出可用范围";
pub(crate) const INVOICING_LINE_INVALID: &str = "一张申请最多填写 100 条开票明细";
pub(crate) const INVOICING_LINE_MUST_BE_POSITIVE: &str = "开票明细的数量和含税单价必须大于零";
pub(crate) const INVOICING_LINE_OUT_OF_RANGE: &str = "开票明细合计超出可用范围";
pub(crate) const INVOICING_LINE_REQUIRED: &str = "开票明细含税合计必须等于本次申请金额";
pub(crate) const INVOICING_SETTLEMENT_MISMATCH: &str = "开票抬头或税号与结算主体档案不一致，请刷新后重新核对";
pub(crate) fn load_posted_receipt_requires_eligible_state() -> Error {
    Error::BusinessLogicError("只有已过账回款可以冲正".into())
}

pub(crate) fn load_posted_refund_receipt_not_found() -> Error {
    Error::NotFound("原回款不存在".into())
}

pub(crate) fn load_posted_refund_receipt_requires_eligible_state() -> Error {
    Error::BusinessLogicError("只有已过账回款可以退款".into())
}

pub(crate) const MARK_POSTED_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的客户回款单可以由最终通过动作过账";
pub(crate) const MARK_RED_INVOICED_REQUIRES_ELIGIBLE_STATE: &str = "只有已登记的发票可以被红冲";
pub(crate) const MARK_REGISTERED_REQUIRES_DRAFT: &str = "只有草稿发票可以登记";
pub(crate) const MATCHES_STATUS_INVALID: &str = "已过账或已冲正的回款单不可编辑";
pub(crate) const NEW_EVIDENCE_REVERSAL_AMOUNT_MUST_BE_POSITIVE: &str = "红冲分配含税金额必须大于零";
pub(crate) const NEW_INVALID: &str = "红票必须引用原蓝票";
pub(crate) const NORMALIZE_AMOUNT_MUST_BE_POSITIVE: &str = "申请金额必须大于零且最多两位小数";
pub(crate) const ORDER_NO_REQUIRED: &str = "回款单号不能为空";
pub(crate) const ORDER_NO_TOO_LONG: &str = "回款单号过长";
pub(crate) fn persist_sales_invoice_allocations_invoicing_blocked() -> Error {
    Error::BusinessLogicError("禁止跨往来主体开票".into())
}

pub(crate) const PREPARE_DATA_INVOICING_CHANGED: &str = "我方开票主体资料已变化，请刷新后重新核对";
pub(crate) const PREPARE_DATA_INVOICING_LINE_INVALID: &str = "请填写至少一条开票明细";
pub(crate) fn prepare_invalid() -> Error {
    Error::ValidationError("登记新回款时请填写回款信息；登记已有草稿时，请打开该草稿并刷新后再提交".into())
}

pub(crate) fn prepare_invoice_invalid() -> Error {
    Error::ValidationError("登记新发票时请填写发票信息；登记已有草稿时，请打开该草稿并刷新后再提交".into())
}

pub(crate) fn query_handler_required() -> Error {
    Error::ValidationError("查询经办人时必须显式选择登记或核销".into())
}

pub(crate) const RECEIVABLE_ACCOUNT_INVALID: &str = "新建应收账户不再支持票款复核状态";
pub(crate) const RECEIVABLE_AMOUNT_MUST_BE_POSITIVE: &str = "应收分录金额必须为正数";
pub(crate) const RECEIVABLE_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的开票申请可以撤回";
pub(crate) fn receivable_command_invalid() -> Error {
    Error::ValidationError("应收登记命令只接受销项发票".into())
}

pub(crate) fn receivable_invoice_invalid() -> Error {
    Error::ValidationError("至少提供一条发票分配".into())
}

pub(crate) fn receivable_not_found() -> Error {
    Error::NotFound("应收分录不存在".into())
}

pub(crate) fn receivable_receivable_not_found() -> Error {
    Error::NotFound("应收项目不存在，请刷新后重新选择".into())
}

pub(crate) fn receivable_write_off_conflict() -> Error {
    Error::ConflictError("应收可核销余额不足（已扣除待审批回款占用），请刷新后调整核销金额".into())
}

pub(crate) const RECORD_REQUIRED: &str = "办理冲正时必须关联原分配记录，请核对原单据";
pub(crate) const RED_FROM_EVIDENCE_AMOUNT_MUST_BE_POSITIVE: &str = "红冲含税金额必须大于零";
pub(crate) fn refund_blocked() -> Error {
    Error::BusinessLogicError("禁止跨往来主体退款".into())
}

pub(crate) const REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的客户回款单可以驳回";
pub(crate) const REJECT_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的开票申请可以驳回";
pub(crate) const REQUEST_AMOUNT_FAILED: &str = "红票反向分配计划未覆盖请求金额";
pub(crate) fn return_invoicing_blocked() -> Error {
    Error::BusinessLogicError(
        "退货红字冲减后的剩余可开票额度不足以覆盖在途或待开票的开票申请占用，请先撤回或关闭多余开票申请"
            .into(),
    )
}

pub(crate) fn sales_order_receivable_missing() -> Error {
    Error::BusinessLogicError("销售单缺少正式应收子账，不能冲减退货红字".into())
}

pub(crate) fn sales_order_receivable_missing_disallowed() -> Error {
    Error::BusinessLogicError("销售单缺少正式应收子账，不能生效销售变更".into())
}

pub(crate) fn sales_return_amount_conflict() -> Error {
    Error::ConflictError("销售退货单已按其他金额过账，请核对原红字分录".into())
}

pub(crate) const SALES_RETURN_AMOUNT_EXCEEDED: &str = "销售退货红字冲减金额超过当前应收或可开票总额";
pub(crate) fn sales_return_amount_must_be_positive() -> Error {
    Error::BusinessLogicError("销售退货红字冲减金额必须大于零".into())
}

pub(crate) fn sales_return_transaction_failed() -> Error {
    Error::Internal("销售退货红字过账需要调用方提供事务".into())
}

pub(crate) fn scope_revision_invalid() -> Error {
    Error::ValidationError("范围版本非法".into())
}

pub(crate) fn settle_customer_receipt_receivable_not_found() -> Error {
    Error::NotFound("应收往来子账不存在".into())
}

pub(crate) const START_APPROVAL_REQUIRES_DRAFT: &str = "只有草稿或已驳回的客户回款单可以提交审批";
pub(crate) const START_REQUIRED: &str = "往来子账序号必须从 1 开始";
pub(crate) const STATUS_TIME_DISALLOWED: &str = "未复核状态不得携带复核人、复核时间与复核证据";
pub(crate) const STATUS_TIME_REQUIRED: &str = "已复核状态必须携带复核人、复核时间与复核证据";
pub(crate) const SUBMISSION_APPROVAL_INVALID: &str = "提交审批至少提供一条核销分配";
pub(crate) const SUBMIT_REQUIRES_DRAFT: &str = "只有草稿可以提交开票申请";
pub(crate) fn tax_amount_missing() -> Error {
    Error::Internal("进项红冲分配缺少净税额".into())
}

pub(crate) fn tax_amount_status_mismatch() -> Error {
    Error::Internal("销项红冲分配净税额状态不一致".into())
}

pub(crate) const TIME_REQUIRED: &str = "复核人、复核时间与复核证据必须同时提供或同时省略";
pub(crate) const UPDATE_REQUIRES_DRAFT: &str = "只有草稿或已驳回的开票申请可以修改";
pub(crate) const UPDATE_REVISION_CONFLICT: &str = "当前资料已有更新版本，请刷新核对后再试";
pub(crate) fn write_off_amount_duplicate() -> Error {
    Error::ValidationError("核销项目不可重复且金额必须大于零".into())
}

pub(crate) const WRITE_OFF_AMOUNT_EXCEEDED: &str = "核销合计超过回款金额";
pub(crate) const WRITE_OFF_AMOUNT_RECEIVABLE_EXCEEDED: &str = "核销金额超过应收分录开放余额";
pub(crate) fn write_off_blocked() -> Error {
    Error::BusinessLogicError("禁止跨往来主体核销".into())
}

pub(crate) fn write_off_invalid() -> Error {
    Error::ValidationError("至少提供一条核销分配".into())
}

pub(crate) const WRITE_OFF_LIMIT_INVALID: &str = "回款核销分配序号已达上限";
pub(crate) const WRITE_OFF_MISMATCH: &str = "核销分录事实与回款行不一致";
pub(crate) const WRITE_OFF_OVERFLOW: &str = "回款核销分配序号区间溢出";
pub(crate) const WRITE_OFF_RECEIVABLE_DISALLOWED: &str = "已核销总额不得超过含税应收总额";
pub(crate) const WRITE_OFF_RECORD_DISALLOWED: &str = "核销分配不能引用其他分配记录";
pub(crate) const WRITE_OFF_SOURCE_DISALLOWED: &str = "核销来源不能重复";
pub(crate) const WRITE_OFF_SOURCE_INVALID: &str = "原回款重提不可改变拟核销来源，请保留原应收分录";

pub(crate) const ORDER_ALLOCATION_INSUFFICIENT: &str =
    "目标销售单对应的原回款有效分配不足，无法按该订单全额退款";
pub(crate) const RECEIPT_ALLOCATION_INSUFFICIENT: &str = "原回款有效分配不足，无法全额反向";

pub(crate) fn refund_excess_receipt_required() -> erp_core::Error {
    erp_core::Error::from("应收子账超收待退，请先完成退款再调减应收金额".to_string())
}

pub(crate) fn gross_below_settled(
    gross_total: erp_core::money::Amount,
    settled_total: erp_core::money::Amount,
) -> erp_core::Error {
    erp_core::Error::from(format!(
        "变更后应收净额（¥{gross_total}）低于已收款核销总额（¥{}），请先完成客户退款或回款冲正",
        settled_total
    ))
}

pub(crate) fn reverse_excess_invoice_required() -> erp_core::Error {
    erp_core::Error::from("应收子账超开待红冲，请先完成红票再调减可开票金额".to_string())
}

pub(crate) fn invoiceable_below_invoiced(
    invoiceable_total: erp_core::money::Amount,
    invoiced_total: erp_core::money::Amount,
) -> erp_core::Error {
    erp_core::Error::from(format!(
        "变更后可开票净额（¥{invoiceable_total}）低于已开票总额（¥{}），请先开具销项红字发票",
        invoiced_total
    ))
}

pub(crate) fn referenced_receipt_not_found() -> Error {
    Error::NotFound("应收账户引用的回款单不存在".into())
}

pub(crate) fn referenced_invoice_not_found() -> Error {
    Error::NotFound("应收账户引用的发票不存在".into())
}
