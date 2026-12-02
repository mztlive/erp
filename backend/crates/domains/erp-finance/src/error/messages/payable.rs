use crate::Error;

pub(crate) const ACCOUNT_MISMATCH: &str = "预存款账户与原批准的账户信息不一致，请刷新后核对";
pub(crate) const ACCOUNT_SUPPLIER_CURRENCY_MISMATCH: &str = "预存款账户与本次批准主体、供应商或币种不一致";
pub(crate) const ACCOUNT_SUPPLIER_MISMATCH: &str = "预存款执行账户与批准主体或供应商不一致";
pub(crate) const AMOUNT_DISALLOWED: &str = "净已收票金额不得超过可收票总额";
pub(crate) const AMOUNT_DISALLOWED_EXCEEDED: &str = "抵扣金额须大于零且不得超过可用留抵余额";
pub(crate) fn amount_overflow() -> Error {
    Error::BusinessLogicError("冲正金额汇总溢出".into())
}

pub(crate) const AMOUNT_PAYMENT_EXCEEDED: &str = "本次冲正金额超过原付款剩余有效金额";
pub(crate) const AMOUNT_PROCUREMENT_MISMATCH: &str = "冻结金额与采购填写的申请金额不一致";
pub(crate) const AMOUNT_PURCHASE_REQUEST_EXCEEDED: &str = "金额超过该采购申请行的可执行额度";
pub(crate) const AMOUNT_RESERVATION_EXCEEDED: &str = "金额超过原申请预存款占用";
pub(crate) fn apply_payment_ledger_payable_not_found() -> Error {
    Error::NotFound("应付分录不存在".into())
}

pub(crate) const APPLY_PURCHASE_RETURN_REDUCTION_PURCHASE_RETURN_AMOUNT_MUST_BE_POSITIVE: &str =
    "采购退货红字金额必须大于零";
pub(crate) const BANK_REFERENCE_AS_DEREF_IS_NONE_OR_INVALID: &str = "充值必须登记真实银行流水";
pub(crate) const CLOSE_REQUIRES_ELIGIBLE_STATE: &str = "只有已批准、部分付款或已付清申请可以关闭原付款授权";
pub(crate) const COLLECTION_ACCOUNT_INVALID: &str = "收款账户审核版本无效";
pub(crate) const CREATE_PAYMENT_INVALID: &str = "每次须创建 1 至 50 份付款申请";
pub(crate) const ENSURE_DEPOSIT_RESERVATION_PAYMENT_CLOSE_ALREADY_CLOSED: &str =
    "原付款申请未批准或授权已关闭";
pub(crate) const ENSURE_EDITABLE_REQUIRES_DRAFT: &str = "只有草稿、驳回或撤回的付款申请可以修改或提交";
pub(crate) const ENSURE_EXECUTION_ALLOCATIONS_PAYMENT_WRITE_OFF_INVALID: &str =
    "登记付款至少提供一条核销分配";
pub(crate) const FOR_SOURCE_WRITE_OFF_SOURCE_DISALLOWED: &str = "核销账本不得混用资金来源";
pub(crate) const FREEZE_REQUIRES_ELIGIBLE_STATE: &str = "只有来源和审批完整的付款申请提交可以冻结材料";
pub(crate) const IDEMPOTENCY_KEY_LEN_INVALID: &str = "请提供有效批量操作号";
pub(crate) const IDENTITY_WRITE_OFF_SOURCE_REQUIRED: &str = "核销资金来源身份不能为空";
pub(crate) const IMAGE_INVALID: &str = "请先上传银行回单图片";
pub(crate) fn invoice_command_not_found() -> Error {
    Error::Internal("进项发票命令收据引用不存在".into())
}

pub(crate) fn invoice_conflict() -> Error {
    Error::ConflictError("发票号码已登记，请勿重复提交".into())
}

pub(crate) fn invoice_missing() -> Error {
    Error::Internal("进项发票缺少号码".into())
}

pub(crate) fn invoicing_rejected_blocked() -> Error {
    Error::BusinessLogicError("子账剩余可收票额度不足，收票被拒绝".into())
}

pub(crate) const LOAD_PAYABLE_OFFSET_FACTS_PAYABLE_NOT_FOUND: &str = "应付分录不存在";
pub(crate) fn load_posted_payment_for_refund_requires_eligible_state() -> Error {
    Error::BusinessLogicError("只有已过账付款可以退款".into())
}

pub(crate) fn load_posted_payment_for_reversal_requires_eligible_state() -> Error {
    Error::BusinessLogicError("只有已过账付款可以冲正".into())
}

pub(crate) const NORMALIZE_COLLECTION_ACCOUNT_INVALID: &str = "预存款方式不使用本次订单银行收款账户";
pub(crate) const PAYABLE_AMOUNT_MUST_BE_POSITIVE: &str = "应付分录金额必须为正数";
pub(crate) fn payable_not_found() -> Error {
    Error::NotFound("冲正应付分录不存在".into())
}

pub(crate) const PAYABLE_PAYABLE_NOT_FOUND: &str = "应付往来子账不存在";
pub(crate) fn payable_subledger_missing() -> Error {
    Error::NotFound("应付往来子账不存在".into())
}

pub(crate) const PAYMENT_ACCOUNT_MISMATCH: &str = "付款账户或方式与表单不一致";
pub(crate) const PAYMENT_ACCOUNT_MISSING: &str = "原付款申请缺少已审核的预存款账户信息";
pub(crate) const PAYMENT_AMOUNT_MUST_BE_POSITIVE: &str = "付款金额必须为正数";
pub(crate) const PAYMENT_AMOUNT_OVERFLOW: &str = "付款申请金额汇总溢出";
pub(crate) const PAYMENT_APPROVAL_CHANGED: &str = "付款申请未批准、审批版本已变化或已存在原占用";
pub(crate) const PAYMENT_APPROVAL_INVALID: &str = "付款申请不在审批中";
pub(crate) const PAYMENT_ATTACHMENT_DISALLOWED: &str = "付款申请附件不得超过 50 个";
pub(crate) const PAYMENT_CLOSE_ALREADY_CLOSED: &str = "付款申请尚未批准、已付清或已关闭";
pub(crate) const PAYMENT_COLLECTION_MISSING: &str = "银行付款缺少已审核的收款账户信息";
pub(crate) const PAYMENT_INVALID: &str = "付款申请可执行额度不足";
pub(crate) fn payment_not_found() -> Error {
    Error::NotFound("原付款不存在".into())
}

pub(crate) const PAYMENT_ORDER_REQUIRED: &str = "付款单号不能为空";
pub(crate) const PAYMENT_ORDER_TOO_LONG: &str = "付款单号过长";
pub(crate) const PAYMENT_PAYABLE_FAILED: &str = "可申请付款余额不足或应付余额异常";
pub(crate) const PAYMENT_PROCUREMENT_DISALLOWED: &str = "预存款充值付款不能作为普通采购付款核销";
pub(crate) const PAYMENT_PROCUREMENT_INVALID: &str = "付款采购应付不在申请范围内";
pub(crate) const PAYMENT_PURCHASE_ORDER_INVALID: &str = "付款申请须包含 1 至 100 张采购单";
pub(crate) fn payment_query_mismatch() -> Error {
    Error::ValidationError("付款申请授权查询模型不匹配".into())
}

pub(crate) const PAYMENT_REQUIRED: &str = "付款或冲正分配不能为空";
pub(crate) const PAYMENT_RESERVATION_INVALID: &str =
    "调整后未付余额不足以覆盖在途付款申请占用，请先释放或关闭在途付款申请";
pub(crate) const PAYMENT_RESERVATION_MISSING: &str = "付款申请缺少原预存款占用";
pub(crate) const PAYMENT_SUBMISSION_INVALID: &str = "付款申请提交版本已达上限";
pub(crate) const PAYMENT_SUBMISSION_MISSING: &str = "付款申请提交材料缺少精确审批实例";
pub(crate) const PAYMENT_SUPPLIER_APPROVAL_MISMATCH: &str = "预存款与原付款申请主体、供应商或审批版本不一致";
pub(crate) fn payment_supplier_disallowed() -> Error {
    Error::ConflictError("原付款已形成供应商留抵，不能直接冲正；请按对应采购办理退货款处理".into())
}

pub(crate) const PAYMENT_SUPPLIER_INVALID: &str = "本付款申请使用供应商预存款，请按原余额方式执行";
pub(crate) const PAYMENT_SUPPLIER_MISMATCH: &str = "付款申请供应商或收款账户与表单不一致";
pub(crate) const PAYMENT_TOO_LONG: &str = "付款执行人标识过长";
pub(crate) const PAYMENT_UNAVAILABLE: &str = "原付款有效分配不足，无法全额反向";
pub(crate) fn payment_write_off_disallowed() -> Error {
    Error::BusinessLogicError("已冲正付款不能再核销".into())
}

pub(crate) const PAYMENT_WRITE_OFF_INVALID: &str = "付款核销分配序号已达上限";
pub(crate) const PAYMENT_WRITE_OFF_OVERFLOW: &str = "付款核销分配序号区间溢出";
pub(crate) const PAYMENT_WRITE_OFF_RESTRICTED: &str = "付款核销只能分配至增加方向的应付分录";
pub(crate) const POST_DEPOSIT_RECHARGE_INVALID: &str = "充值必须有独立批准用途";
pub(crate) const POST_FROM_EXECUTION_PAYMENT_REQUIRED: &str = "付款执行人不能为空";
pub(crate) const POST_FROM_EXECUTION_REQUIRES_DRAFT: &str = "只有草稿状态的供应商付款单可以由付款任务过账";
pub(crate) const PROCUREMENT_MISMATCH: &str = "冻结申请总额与逐采购表单不一致";
pub(crate) const PROCUREMENT_PAYABLE_CHANGED: &str = "采购变更后应付金额超出可表示范围";
pub(crate) const PROCUREMENT_PAYABLE_CHANGED_DISALLOWED: &str = "采购变更后的应付净额和可收票净额不得为负";
pub(crate) const PROCUREMENT_PAYABLE_DISALLOWED: &str = "同一采购应付不能在本批次重复申请";
pub(crate) const PROCUREMENT_PAYABLE_DUPLICATE: &str = "同一申请不得重复冻结采购应付";
pub(crate) const PROCUREMENT_PAYABLE_INVALID: &str = "冲正采购应付不在申请范围内";
pub(crate) const PROCUREMENT_PAYABLE_PAYMENT_INVALID: &str = "采购应付不在付款申请范围内";
pub(crate) const PROCUREMENT_PAYABLE_SOURCE_CHANGED_MISMATCH: &str = "采购变更应付来源或供应商不一致";
pub(crate) const PROCUREMENT_PAYMENT_BLOCKED: &str = "执行采购不在原付款申请内";
pub(crate) const PROCUREMENT_PAYMENT_DISALLOWED: &str = "已关联采购付款或已过账的付款单不能改为预存款充值";
pub(crate) const PROCUREMENT_PAYMENT_EMPTY: &str = "逐申请采购付款分配身份为空或重复";
pub(crate) const PROCUREMENT_PAYMENT_MISSING: &str = "采购付款申请缺少正式销售来源";
pub(crate) const PROCUREMENT_PAYMENT_OVERFLOW: &str = "逐申请采购付款分配合计溢出";
pub(crate) const PROCUREMENT_PAYMENT_REQUIRED: &str = "逐申请采购付款分配合计必须等于实际付款金额";
pub(crate) const PROCUREMENT_REVISION_DISALLOWED: &str = "采购版本含税金额不得为负";
pub(crate) const PROCUREMENT_SCOPE_MISMATCH: &str = "冻结采购范围与表单不一致";
pub(crate) const PROCUREMENT_SOURCE_INVALID: &str = "采购来源跨我方主体，请分组分别申请";
pub(crate) const PROCUREMENT_SOURCE_MISMATCH: &str = "资金执行采购修订与原批准来源不一致";
pub(crate) fn purchase_order_payable_missing() -> Error {
    Error::BusinessLogicError("采购单缺少正式应付子账".into())
}

pub(crate) fn purchase_order_payable_procurement_missing_disallowed() -> Error {
    Error::BusinessLogicError("采购单缺少正式应付子账，不能生效采购变更".into())
}

pub(crate) fn purchase_order_payable_purchase_return_missing_disallowed() -> Error {
    Error::BusinessLogicError("采购单缺少正式应付子账，不能过账采购退货红字".into())
}

pub(crate) const PURCHASE_REQUEST_PAYMENT_MUST_BE_POSITIVE: &str = "逐采购申请或付款金额必须大于零";
pub(crate) fn purchase_return_amount_conflict() -> Error {
    Error::ConflictError("采购退货已按其他金额过账红字".into())
}

pub(crate) const PURCHASE_RETURN_AMOUNT_DISALLOWED: &str = "采购退货红字金额不得超过应付总额或可收票总额";
pub(crate) fn purchase_return_amount_must_be_positive() -> Error {
    Error::BusinessLogicError("采购退货红字金额必须大于零".into())
}

pub(crate) fn purchase_return_supplier_mismatch() -> Error {
    Error::BusinessLogicError("采购退货供应商与应付子账不一致".into())
}

pub(crate) fn purchase_return_transaction_failed() -> Error {
    Error::Internal("采购退货红字过账需要调用方提供事务".into())
}

pub(crate) fn quantity_mismatch() -> Error {
    Error::Internal("反向分配与序号数量不一致".into())
}

pub(crate) const QUERY_DISALLOWED: &str = "查询条件不能超过 200 个字符";
pub(crate) const RECORD_REVERSAL_REQUIRES_ELIGIBLE_STATE: &str = "只有仍有有效金额的已过账付款可以冲正";
pub(crate) const REFUND_PAYMENT_EXCEEDED: &str = "现金退款超过原付款剩余有效金额";
pub(crate) const REQUIRE_PAYMENT_REQUEST_BASIS_SUPPLIER_PAYMENT_MISSING: &str =
    "供应商付款缺少已审核的我方付款主体信息";
pub(crate) const RESERVATION_PAYMENT_EXCEEDED: &str = "预存款占用超过付款批准剩余额度";
pub(crate) const RESERVATION_WRITE_OFF_INVALID: &str = "预存款仍有占用或扣款待核销，请先核实原执行结果";
pub(crate) const RESERVE_DEPOSIT_PAYMENT_INVALID: &str = "原付款申请未批准预存款执行方式";
pub(crate) const REVERSE_PAYMENT_PAYMENT_INVALID: &str = "付款申请没有可冲正的付款";
pub(crate) const SELECTION_PURCHASE_ORDER_DUPLICATE: &str = "同一申请不得重复选择采购单";
pub(crate) const SOURCE_AMOUNT_INVALID: &str = "请核对抵扣来源、金额及当前任务版本后提交";
pub(crate) const SUBMISSION_PROCUREMENT_MISMATCH: &str = "提交时采购应付总额、有效已付与剩余应付不一致";
pub(crate) const SUPPLIER_PAYMENT_DUPLICATE: &str = "供应商付款已存在过账身份事实，禁止覆盖";
pub(crate) const SUPPLIER_PAYMENT_INVALID: &str = "供应商付款须通过付款执行入口过账";
pub(crate) const SUPPLIER_PAYMENT_MISSING: &str = "供应商付款缺少原付款申请身份";
pub(crate) const SUPPLIER_PAYMENT_PROCUREMENT_MISSING: &str = "供应商付款缺少逐申请采购付款分配";
pub(crate) const SUPPLIER_PAYMENT_RESTRICTED: &str = "留抵只能用于同一供应商和同一付款主体";
pub(crate) fn supplier_refund_blocked() -> Error {
    Error::BusinessLogicError("禁止跨供应商退款".into())
}

pub(crate) fn supplier_write_off_blocked() -> Error {
    Error::BusinessLogicError("禁止跨供应商核销".into())
}

pub(crate) const VALIDATE_ALLOCATIONS_PROCUREMENT_PAYABLE_DUPLICATE: &str = "同一采购应付不得重复分配";
pub(crate) const VALIDATE_FUNDING_SUBMISSION_PAYMENT_ACCOUNT_MISSING: &str = "预存款付款缺少已审核的账户信息";
pub(crate) const VALIDATE_SUBMISSION_LINE_PROCUREMENT_PAYABLE_INVALID: &str = "冻结采购应付不在申请表单内";
pub(crate) const WRITE_OFF_AMOUNT_EXCEEDED: &str = "核销金额超过应付分录开放余额";
pub(crate) const WRITE_OFF_AMOUNT_OVERFLOW: &str = "核销金额合计溢出";
pub(crate) const WRITE_OFF_PAYABLE_DISALLOWED: &str = "已核销总额不得超过含税应付总额";
pub(crate) const WRITE_OFF_PAYMENT_EXCEEDED: &str = "核销合计超过付款金额";
pub(crate) const WRITE_OFF_PAYMENT_MISMATCH: &str = "核销分录事实与付款行不一致";
pub(crate) const WRITE_OFF_PAYMENT_REQUIRED: &str = "核销分配合计必须等于付款金额";
pub(crate) const WRITE_OFF_SOURCE_DISALLOWED: &str = "反向核销不得混用资金来源";
pub(crate) const WRITE_OFF_SOURCE_INVALID: &str = "核销资金来源身份须先规范化";
pub(crate) const WRITE_OFF_SOURCE_REQUIRED: &str = "核销必须且只能关联一个真实资金来源";
pub(crate) const WRITE_OFF_SOURCE_TOO_LONG: &str = "核销资金来源身份过长";

pub(crate) const PAYMENT_REQUEST_COUNT_OUT_OF_RANGE: &str = "付款申请总数超过范围";
