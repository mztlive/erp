//! 按业务能力管理的错误文案。

pub(crate) mod approval {
    pub(crate) const APPROVAL_SUBMISSION_REVISION_CHANGED: &str = "审批提交版本已变化，请刷新后重试";
}

pub(crate) mod command_receipt {
    use crate::Error;

    pub(crate) fn command_invalid() -> Error {
        Error::Internal("业务命令收据格式无效".into())
    }

    pub(crate) fn submission_conflict() -> Error {
        Error::ConflictError("同一操作号已用于不同提交，请重新发起操作".into())
    }
}

pub(crate) mod customer_refund {
    use crate::Error;

    pub(crate) fn amount_out_of_range() -> Error {
        Error::BusinessLogicError("累计冲正金额超出精度".into())
    }

    pub(crate) fn customer_refund_disallowed() -> Error {
        Error::BusinessLogicError("原回款未关联经营客户，不能退款".into())
    }

    pub(crate) fn receivable_refund_blocked() -> Error {
        Error::BusinessLogicError("按原应收分录退款由冲减分录完成".into())
    }

    pub(crate) fn receivable_refund_unsupported() -> Error {
        Error::ValidationError(
            "按原应收分录直接退款暂不支持审批过账，请选择已过账的原客户回款发起退款".into(),
        )
    }

    pub(crate) fn refund_amount_out_of_range() -> Error {
        Error::BusinessLogicError("累计退款与冲正金额超出精度".into())
    }

    pub(crate) const REFUND_RECEIVABLE_ALSO_SET: &str = "原回款与原应收只能指向其一";

    pub(crate) const REFUND_SOURCE_RECEIPT_NOT_POSTED: &str = "只有已过账的客户回款才能发起退款";

    pub(crate) const CUSTOMER_REFUND_NOT_FOUND: &str = "客户退款单不存在";

    pub(crate) const CUSTOMER_REFUND_APPROVAL_STARTED: &str = "客户退款单已经提交或启动过审批";

    pub(crate) const REFUND_AND_REVERSAL_EXCEED_RECEIPT: &str = "累计退款与回款冲正金额不得超过原回款金额";

    pub(crate) const REFUND_RECEIVABLE_SOURCE_REQUIRED: &str = "退款必须指向原回款或原应收";
}

pub(crate) mod payment_reversal {
    pub(crate) const PAYMENT_REVERSAL_NOT_FOUND: &str = "付款冲正单不存在";

    pub(crate) const PAYMENT_REVERSAL_APPROVAL_STARTED: &str = "付款冲正单已经提交或启动过审批";

    pub(crate) const TOTAL_REVERSAL_EXCEEDS_PAYMENT: &str = "累计冲正金额不得超过原付款金额";
}

pub(crate) mod purchase_return {
    use crate::Error;

    pub(crate) fn line_payable_disallowed() -> Error {
        Error::ValidationError("明细拟红字应付冲减金额不能为负数".into())
    }

    pub(crate) fn purchase_line_purchase_return_disallowed() -> Error {
        Error::ValidationError("同一采购明细不能在单张采购退货单中重复出现".into())
    }

    pub(crate) fn return_line_invalid() -> Error {
        Error::ValidationError("至少提供一条退货明细".into())
    }

    pub(crate) fn supplier_line_required() -> Error {
        Error::ValidationError("公司仓退供应商时每条明细必须指定出库仓库".into())
    }

    pub(crate) const PURCHASE_RETURN_APPROVAL_STARTED: &str = "采购退货单已经提交或启动过审批";
}

pub(crate) mod receipt_reversal {
    pub(crate) const RECEIPT_REVERSAL_NOT_FOUND: &str = "回款冲正单不存在";

    pub(crate) const RECEIPT_REVERSAL_APPROVAL_STARTED: &str = "回款冲正单已经提交或启动过审批";

    pub(crate) const TOTAL_REVERSAL_EXCEEDS_RECEIPT: &str = "累计冲正金额不得超过原回款金额";
}

pub(crate) mod returns {
    use crate::Error;

    pub(crate) const ACCEPTANCE_NOTE_TOO_LONG: &str = "验收备注过长";
    pub(crate) const ACCEPTANCE_PRODUCT_INVALID: &str = "仅验收合格的商品可以重新入库";
    pub(crate) const AMOUNT_APPROVAL_DISALLOWED: &str = "红字冲减金额不能为负数或超过已审批金额";
    pub(crate) const AMOUNT_APPROVAL_MUST_BE_POSITIVE: &str =
        "手工确认的红字金额必须大于零且不超过已审批金额";
    pub(crate) const AMOUNT_DISALLOWED: &str = "累计金额不得超过原金额";
    pub(crate) fn amount_procurement_approval_exceeded() -> Error {
        Error::ConflictError("本次金额超过采购超付待退余额，审批中的退款或留抵已占用".into())
    }

    pub(crate) fn amount_procurement_exceeded() -> Error {
        Error::ConflictError("本次金额超过采购方案剩余可处理金额，审批中的金额也已占用".into())
    }

    pub(crate) const AMOUNT_REQUIRED: &str = "调整按实收计算的红字金额时必须填写说明";
    pub(crate) const AMOUNT_SCOPE_OUT_OF_RANGE: &str = "实收红字金额超出允许范围";
    pub(crate) const APPROVAL_PURCHASE_RETURN_INVALID: &str = "审批中的采购退货单请先撤回审批后再作废";
    pub(crate) const APPROVAL_SALES_RETURN_INVALID: &str = "审批中的销售退货处理单请先撤回审批后再作废";
    pub(crate) const APPROVAL_SUBMISSION_REVISION_CHANGED: &str = "审批提交版本已变化，请刷新后重试";
    pub(crate) const APPROVAL_SUBMISSION_REVISION_OVERFLOW: &str = "审批提交版本溢出";
    pub(crate) const ATTACHMENT_FAILED: &str = "异常凭证附件不能超过 10 份";
    pub(crate) const ATTACHMENT_FAILED_REQUIRED: &str = "异常凭证附件标识不能为空";
    pub(crate) const CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的付款冲正单可以撤回审批";
    pub(crate) const CONFIRM_KEEP_IN_WAREHOUSE_REQUIRES_ELIGIBLE_STATE: &str =
        "只有退公司仓且履约中的退货减量售后单可以确认留仓自售";
    pub(crate) const CREATE_REQUIRED: &str = "创建人不能为空";
    pub(crate) const CREATE_TOO_LONG: &str = "创建人标识过长";
    pub(crate) const CUSTOMER_SUPPLIER_DISALLOWED: &str = "已确认生效的客户直退供应商单不能手动作废";
    pub(crate) const CUSTOMER_SUPPLIER_INVALID: &str =
        "客户直退供应商单按红字和款票进度结案，历史单据请先核对原结案记录";
    pub(crate) const ENSURE_EDITABLE_DRAFT_REQUIRES_DRAFT: &str = "只有草稿或已驳回状态的采购退货单可以编辑";
    pub(crate) const ENSURE_IN_APPROVAL_FOR_FINALIZE_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的采购退货单可以在审批通过后生效";
    pub(crate) const ENSURE_MUTABLE_VERSION_VOID_HANDLE_INVALID: &str = "已完成或作废的处理单不可继续操作";
    pub(crate) const ENSURE_OUTBOUND_EXECUTABLE_PURCHASE_RETURN_STATUS_DISALLOWED: &str =
        "当前采购退货单状态不允许执行出库";
    pub(crate) fn ensure_requires_draft() -> Error {
        Error::ConflictError("只有草稿或已驳回单据可以修改".into())
    }

    pub(crate) const HANDLE_APPROVAL_MISSING: &str = "售后处理单缺少已审批红字金额";
    pub(crate) const HANDLE_PROCUREMENT_DISALLOWED: &str = "当前销售售后处理单不能由采购退回";
    pub(crate) const HANDLE_RECORD_DISALLOWED: &str = "当前售后处理单不能记录红字过账";
    pub(crate) const HANDLE_REVISION_CHANGED: &str = "处理单版本已变化，请刷新后重试";
    pub(crate) const HANDLE_SUPPLIER_DISALLOWED: &str = "当前销售售后处理单不能确认免供应商追偿";
    pub(crate) fn handler_disallowed() -> Error {
        Error::Forbidden("财务经办人不得兼任复核人".into())
    }

    pub(crate) const HANDLER_REQUIRED: &str = "财务经办人不能为空";
    pub(crate) const HANDLER_TOO_LONG: &str = "经办人标识过长";
    pub(crate) const MARK_COMPLETED_WITH_NOTE_NOTE_TOO_LONG: &str = "结案备注过长";
    pub(crate) const MARK_COMPLETED_WITH_NOTE_REQUIRES_ELIGIBLE_STATE: &str =
        "只有已退货状态的采购退货单可标记完成";
    pub(crate) const MARK_PENDING_EXECUTION_REQUIRES_PENDING_APPROVAL: &str =
        "只有草稿或审批中的采购退货单可进入待执行";
    pub(crate) const MARK_POSTED_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的付款冲正单可以由最终通过动作过账";
    pub(crate) const NOTE_TOO_LONG: &str = "出库备注过长";
    pub(crate) const ORDER_NO_REQUIRED: &str = "冲正单号不能为空";
    pub(crate) const ORDER_NO_TOO_LONG: &str = "冲正单号过长";
    pub(crate) const PAYABLE_AMOUNT_DISALLOWED: &str = "红字应付冲减金额不能为负数";
    pub(crate) const PROCUREMENT_REASON_REQUIRED: &str = "采购退回原因不能为空";
    pub(crate) const PROCUREMENT_REASON_TOO_LONG: &str = "采购退回原因过长";
    pub(crate) const PURCHASE_RETURN_AMOUNT_REQUIRED: &str = "采购退货红字金额必须等于已审批金额且不能为负数";
    pub(crate) const PURCHASE_RETURN_ORDER_NO_REQUIRED: &str = "采购退货单号不能为空";
    pub(crate) const PURCHASE_RETURN_ORDER_NO_TOO_LONG: &str = "采购退货单号过长";
    pub(crate) const PURCHASE_RETURN_RECORD_DISALLOWED: &str = "当前采购退货单不能记录红字过账";
    pub(crate) const PURCHASE_RETURN_RETURN_INCOMPLETE: &str =
        "采购退货单尚未完成退货出库或供应商收货确认，不能结案";
    pub(crate) const PURCHASE_RETURN_REVISION_CHANGED: &str = "采购退货单版本已变化，请刷新后重试";
    pub(crate) const PURCHASE_RETURN_STATUS_DISALLOWED: &str = "当前采购退货单状态不允许作废";
    pub(crate) const PURCHASE_RETURN_STATUS_RETURN_DISALLOWED: &str = "当前采购退货单状态不允许标记已退货";
    pub(crate) const QUANTITY_DISALLOWED: &str = "可重新入库数量不得为负";
    pub(crate) const QUANTITY_DISALLOWED_EXCEEDED: &str = "可重新入库数量不得超过实际退回数量";
    pub(crate) const QUANTITY_FULFILLMENT_EXCEEDED: &str = "累计退回数量超过原履约数量，请核对退货记录";
    pub(crate) const QUANTITY_MUST_BE_POSITIVE: &str = "申请退回数量必须为正数";
    pub(crate) const QUANTITY_OVERFLOW: &str = "累计不合格数量溢出";
    pub(crate) const QUANTITY_PROCUREMENT_EXCEEDED: &str =
        "实际退回数量超过本采购当前可直退数量，请核对已登记记录";
    pub(crate) const QUANTITY_SCOPE_OUT_OF_RANGE: &str = "退回数量超出范围";
    pub(crate) const REASON_REQUIRED: &str = "冲正原因不能为空";
    pub(crate) const REASON_TOO_LONG: &str = "冲正原因过长";
    pub(crate) const RECORD_CREDIT_POSTING_ADJUSTMENT_REQUIRES_ELIGIBLE_STATE: &str =
        "只有少收红字确认可以记录核定金额说明";
    pub(crate) const RECORD_RESHIP_QUANTITY_DISALLOWED: &str = "累计补发数量不能超过异常申请数量";
    pub(crate) const RECORD_RESHIP_QUANTITY_MUST_BE_POSITIVE: &str = "补发数量必须大于 0";
    pub(crate) const RECORD_RESHIP_QUANTITY_OVERFLOW: &str = "补发数量累计溢出";
    pub(crate) const RECORD_WAREHOUSE_INSPECTION_QUANTITY_DISALLOWED: &str = "实际退回数量不得为负";
    pub(crate) const RECORD_WAREHOUSE_INSPECTION_QUANTITY_DISALLOWED_EXCEEDED: &str =
        "实际退回数量不得超过申请数量";
    pub(crate) const RECORD_WAREHOUSE_INSPECTION_QUANTITY_OVERFLOW: &str = "累计可入库数量溢出";
    pub(crate) const REFUND_HANDLER_DISALLOWED: &str = "退款经办人不得兼任复核人";
    pub(crate) const REFUND_ORDER_NO_REQUIRED: &str = "退款单号不能为空";
    pub(crate) const REFUND_ORDER_NO_TOO_LONG: &str = "退款单号过长";
    pub(crate) const REFUND_REASON_REQUIRED: &str = "退款原因不能为空";
    pub(crate) const REFUND_REASON_TOO_LONG: &str = "退款原因过长";
    pub(crate) const REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的付款冲正单可以驳回";
    pub(crate) const RETURN_HANDLE_REQUIRED: &str = "退货处理号不能为空";
    pub(crate) const RETURN_HANDLE_TOO_LONG: &str = "退货处理号过长";
    pub(crate) const RETURN_LINE_ACCEPTANCE_INVALID: &str = "该退货明细已足额完成仓储验收，请勿重复验收";
    pub(crate) const RETURN_LINE_APPROVAL_MISSING: &str =
        "退货明细缺少已审批参考含税单价，请填写核定金额及说明";
    pub(crate) const RETURN_LINE_DISALLOWED: &str = "退货明细实收数量或参考含税单价不能为负数";
    pub(crate) const RETURN_LINE_DUPLICATE: &str = "退货明细不得重复，实际退回数量必须大于零";
    pub(crate) const RETURN_LINE_INVALID: &str = "同一退货明细多次分批验收须退入同一仓库";
    pub(crate) const RETURN_LINE_MISSING: &str = "退货明细缺少实际入库数量";
    pub(crate) const RETURN_PROCUREMENT_CHANGED: &str = "退货行已变化或不属于当前采购，请刷新后重试";
    pub(crate) const RETURN_PURCHASE_RETURN_DISALLOWED: &str = "已退货出库的采购退货单不能作废";
    pub(crate) const RETURN_QUANTITY_MUST_BE_POSITIVE: &str = "退货数量必须为正数";
    pub(crate) const RETURN_SUBMISSION_INVALID: &str = "退货提交标识无效，请重新打开登记窗口";
    pub(crate) const SUPPLIER_REFUND_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的供应商退款单可以撤回审批";
    pub(crate) const CUSTOMER_RECEIPT_REVERSAL_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的回款冲正单可以撤回审批";
    pub(crate) const CUSTOMER_REFUND_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的客户退款单可以撤回审批";
    pub(crate) const PURCHASE_RETURN_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的采购退货单可以撤回审批";
    pub(crate) const SALES_RETURN_CASE_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的销售退货处理单可以撤回审批";
    pub(crate) const RETURNS_ENSURE_EDITABLE_DRAFT_REQUIRES_DRAFT: &str =
        "只有草稿或已驳回状态的销售退货处理单可以编辑";
    pub(crate) const RETURNS_ENSURE_IN_APPROVAL_FOR_FINALIZE_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的销售退货处理单可以在审批通过后生效";
    pub(crate) const SUPPLIER_REFUND_POSTING_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的供应商退款单可以由最终通过动作过账";
    pub(crate) const CUSTOMER_RECEIPT_REVERSAL_POSTING_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的回款冲正单可以由最终通过动作过账";
    pub(crate) const CUSTOMER_REFUND_POSTING_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的客户退款单可以由最终通过动作过账";
    pub(crate) const RETURNS_NORMALIZE_REQUIRED_TEXT: &str = "财务复核人不能为空";
    pub(crate) const RETURNS_QUANTITY_DISALLOWED: &str = "已补发数量不得为负或超过申请数量";
    pub(crate) const RETURNS_QUANTITY_OVERFLOW: &str = "累计实际退回数量溢出";
    pub(crate) const RETURNS_REASON_REQUIRED: &str = "原因不能为空";
    pub(crate) const RETURNS_REASON_TOO_LONG: &str = "原因过长";
    pub(crate) const SUPPLIER_REFUND_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的供应商退款单可以驳回";
    pub(crate) const CUSTOMER_RECEIPT_REVERSAL_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的回款冲正单可以驳回";
    pub(crate) const CUSTOMER_REFUND_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的客户退款单可以驳回";
    pub(crate) const PURCHASE_RETURN_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的采购退货单可以驳回";
    pub(crate) const SALES_RETURN_CASE_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的销售退货处理单可以驳回";
    pub(crate) const RETURNS_RETURN_LINE_INVALID: &str = "每次登记 1 至 100 条实际退货明细";
    pub(crate) const SUPPLIER_REFUND_SUBMISSION_REQUIRES_DRAFT_OR_REJECTED: &str =
        "只有草稿或已驳回状态的供应商退款单可以提交审批";
    pub(crate) const CUSTOMER_RECEIPT_REVERSAL_SUBMISSION_REQUIRES_DRAFT_OR_REJECTED: &str =
        "只有草稿或已驳回状态的回款冲正单可以提交审批";
    pub(crate) const CUSTOMER_REFUND_SUBMISSION_REQUIRES_DRAFT_OR_REJECTED: &str =
        "只有草稿或已驳回状态的客户退款单可以提交审批";
    pub(crate) const PURCHASE_RETURN_SUBMISSION_REQUIRES_DRAFT_OR_REJECTED: &str =
        "只有草稿或已驳回状态的采购退货单可以提交审批";
    pub(crate) const SALES_RETURN_CASE_SUBMISSION_REQUIRES_DRAFT_OR_REJECTED: &str =
        "只有草稿或已驳回状态的销售退货处理单可以提交审批";
    pub(crate) const RETURNS_UPDATE_REQUIRES_DRAFT: &str = "只有草稿或已驳回的退款可编辑";
    pub(crate) const SET_CREDIT_PLAN_AMOUNT_DISALLOWED: &str = "红字冲减金额不能为负数";
    pub(crate) const SHORT_RECEIPT_CREDIT_AMOUNT_REQUIRES_COMPLETED: &str =
        "只有已完成仓储验收且存在少收的待处理售后单可以确认红字金额";
    pub(crate) const SOURCE_FULFILLMENT_REQUIRED: &str = "来源履约事实类型与明细标识必须同时提供";
    pub(crate) const START_APPROVAL_REQUIRES_DRAFT: &str = "只有草稿或已驳回状态的付款冲正单可以提交审批";
    pub(crate) const SUPPLIER_PURCHASE_RETURN_INVALID: &str =
        "只有公司仓退供应商的采购退货单需要执行仓库出库";
    pub(crate) const UPDATE_REQUIRES_DRAFT: &str = "只有草稿或已驳回的冲正单可编辑";
    pub(crate) const UPDATE_VOID_HANDLE_INVALID: &str = "已完成或作废的处理单不可编辑";
    pub(crate) const VALIDATE_ACTOR_PAIR_HANDLER_DISALLOWED: &str = "财务经办人与复核人不得相同";
    pub(crate) const VALIDATE_ACTOR_PAIR_NORMALIZE_REQUIRED_TEXT: &str = "复核人标识过长";
    pub(crate) const VOID_HANDLE_DUPLICATE: &str = "已完成或作废的处理单不可重复结案";
    pub(crate) const VOID_HANDLE_INVALID: &str = "已完成或作废的处理单不可作废";
    pub(crate) const VOID_PURCHASE_RETURN_DUPLICATE: &str = "已完成或作废的采购退货单不可重复结案";
    pub(crate) const VOID_PURCHASE_RETURN_INVALID: &str = "已完成或作废的采购退货单不可作废";
    pub(crate) const VOID_REASON_TOO_LONG: &str = "作废原因过长";
    pub(crate) const VOID_RETURN_ORDER_INVALID: &str = "已完成或作废的退货单不可编辑";
}

pub(crate) mod sales_return {
    use crate::Error;

    pub(crate) fn return_case_for_original_buyer_not_found() -> Error {
        Error::NotFound("找不到售后单，无法解析原采购负责人".into())
    }

    pub(crate) fn return_case_id_missing() -> Error {
        Error::ValidationError("缺少售后单 ID，无法解析原采购负责人".into())
    }

    pub(crate) fn return_procurement_source_unconfirmed() -> Error {
        Error::ConflictError("售后单尚未确认原采购来源，请完成采购溯源后再提交".into())
    }

    pub(crate) fn return_source_purchase_id_invalid() -> Error {
        Error::ValidationError("售后单关联的原采购单 ID 无效，请核对采购来源".into())
    }

    pub(crate) fn return_quantity_overflow() -> Error {
        Error::ValidationError("退货数量汇总溢出".into())
    }

    pub(crate) fn net_fulfillment_quantity_overflow() -> Error {
        Error::ValidationError("净履约数量计算溢出".into())
    }

    pub(crate) fn line_amount_disallowed() -> Error {
        Error::ValidationError("明细拟红字冲减金额不能为负数".into())
    }

    pub(crate) fn return_line_failed() -> Error {
        Error::ValidationError("至少提供一条异常或退货明细".into())
    }

    pub(crate) const SALES_RETURN_APPROVAL_STARTED: &str = "销售退货处理单已经提交或启动过审批";
}

pub(crate) mod sales_return_query {
    use crate::Error;

    pub(crate) fn sales_return_handle_not_found() -> Error {
        Error::NotFound("销售退货处理单不存在".into())
    }
}

pub(crate) mod shared {
    pub(crate) const RECORD_CHANGED: &str = "原资金记录已变化，请刷新后重试";

    pub(crate) const REVERSAL_AMOUNT_NOT_POSITIVE: &str = "冲正金额必须为正数";

    pub(crate) const DOCUMENT_ALREADY_REVERSED: &str = "已冲正单据不能再过账";

    pub(crate) const REFUND_ALREADY_REVERSED: &str = "已冲正退款不能再过账";

    pub(crate) const REFUND_AMOUNT_NOT_POSITIVE: &str = "退款金额必须为正数";
}

pub(crate) mod supplier_refund {
    use crate::Error;

    pub(crate) fn payable_refund_blocked() -> Error {
        Error::BusinessLogicError("按原应付分录退款由冲减分录完成".into())
    }

    pub(crate) const SUPPLIER_REFUND_NOT_FOUND: &str = "供应商退款单不存在";

    pub(crate) const SUPPLIER_REFUND_APPROVAL_STARTED: &str = "供应商退款单已经提交或启动过审批";

    pub(crate) const REFUND_PAYABLE_ALSO_SET: &str = "原付款与原应付只能指向其一";

    pub(crate) const TOTAL_REFUND_EXCEEDS_PAYMENT: &str = "累计退款金额不得超过原付款金额";

    pub(crate) const REFUND_PAYABLE_SOURCE_REQUIRED: &str = "退款必须指向原付款或原应付";
}

impl crate::Error {
    pub(crate) fn net_effective_quantity_overflow() -> Self {
        Self::ValidationError("净有效数量计算溢出".into())
    }
}
