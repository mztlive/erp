use crate::Error;

pub(crate) fn account_access_account_not_found() -> Error {
    Error::NotFound("预存款账户不存在".into())
}

pub(crate) fn account_binding_missing() -> Error {
    Error::BusinessLogicError("资金消息缺少财务账户绑定".into())
}

pub(crate) fn account_blocked() -> Error {
    Error::BusinessLogicError("账户仍待对账，请先完成差异结案".into())
}

pub(crate) fn account_connection_account_not_found() -> Error {
    Error::NotFound("连接预存款账户不存在".into())
}

pub(crate) fn account_connection_forbidden() -> Error {
    Error::Forbidden("资金账户与所选连接不属于同一供应商，请重新核对账户和连接".into())
}

pub(crate) fn account_not_found() -> Error {
    Error::NotFound("原资金账户不存在".into())
}

pub(crate) fn account_procurement_not_found() -> Error {
    Error::NotFound("原采购生效修订不存在".into())
}

pub(crate) const ACCOUNT_SOURCE_INVALID: &str = "预存款账户没有来源授权关系";
pub(crate) fn account_time_out_of_range() -> Error {
    Error::ValidationError("账户建立时间超出范围".into())
}

pub(crate) fn application_transaction_not_found() -> Error {
    Error::NotFound("原资金证据不存在".into())
}

pub(crate) fn apply_bind_connection_supplier_connection_not_found() -> Error {
    Error::NotFound("供应商连接不存在".into())
}

pub(crate) fn apply_blocked() -> Error {
    Error::BusinessLogicError("自动余额执行尚不支持其他收费项目".into())
}

pub(crate) fn apply_not_found() -> Error {
    Error::NotFound("原充值银行回单不存在".into())
}

pub(crate) fn apply_pay_recharge_not_found() -> Error {
    Error::NotFound("充值申请不存在".into())
}

pub(crate) fn apply_receive_recharge_blocked() -> Error {
    Error::BusinessLogicError("充值缺少批准依据".into())
}

pub(crate) fn apply_receive_recharge_payment_not_found() -> Error {
    Error::NotFound("实际充值付款不存在".into())
}

pub(crate) fn apply_reserve_procurement_not_found() -> Error {
    Error::NotFound("采购直连执行组不存在，请刷新后核对".into())
}

pub(crate) fn apply_reserve_purchase_order_not_found() -> Error {
    Error::NotFound("采购单不存在".into())
}

pub(crate) fn apply_reserve_supplier_not_found() -> Error {
    Error::NotFound("供应商直连不存在，请核对连接配置".into())
}

pub(crate) fn apply_settle_usage_not_found() -> Error {
    Error::NotFound("原预存款使用不存在".into())
}

pub(crate) fn asset_is_usable_at_now_forbidden() -> Error {
    Error::Forbidden("银行回单已不可用".into())
}

pub(crate) fn attachment_not_found() -> Error {
    Error::NotFound("资金核验附件不存在，请重新上传".into())
}

pub(crate) fn attachment_unavailable() -> Error {
    Error::Forbidden("资金核验附件不可用，请通过安全检查后重试".into())
}

pub(crate) fn balance_value_account_reference_forbidden() -> Error {
    Error::Forbidden("余额观察不属于当前资金账号".into())
}

pub(crate) fn binding_missing() -> Error {
    Error::BusinessLogicError("资金调查缺少已核验的财务账号绑定".into())
}

pub(crate) const BINDING_SUPPLIER_ACCOUNT_BLOCKED: &str = "请先核验并绑定供应商预存款账户";
pub(crate) fn binding_supplier_blocked() -> Error {
    Error::BusinessLogicError("请先核验并绑定供应商预存款账户".into())
}

pub(crate) fn budget_approved_other_zero_blocked() -> Error {
    Error::BusinessLogicError("当前余额执行尚不支持其他收费项目".into())
}

pub(crate) fn claim_account_not_found() -> Error {
    Error::NotFound("资金调查账户不存在".into())
}

pub(crate) fn code_failed() -> Error {
    Error::Internal("操作身份编码失败".into())
}

pub(crate) fn collection_account_blocked() -> Error {
    Error::BusinessLogicError("充值收款账户不属于供应商或已失效".into())
}

pub(crate) fn collection_account_changed() -> Error {
    Error::ConflictError("充值收款账户已变化".into())
}

pub(crate) const CONNECTION_ACCOUNT_NOT_FOUND: &str = "连接预存款账户不存在";
pub(crate) fn connection_account_owner_mismatch() -> Error {
    Error::BusinessLogicError("执行组连接与当前资金账户归属不一致".into())
}

pub(crate) fn connection_forbidden() -> Error {
    Error::Forbidden("资金消息账号不属于原技术连接".into())
}

pub(crate) fn connection_not_found() -> Error {
    Error::NotFound("资金消息原连接不存在".into())
}

pub(crate) const CONNECTION_PAYMENT_MISMATCH: &str = "连接、付款主体或外部资金账号与资金保障不一致";
pub(crate) const COVERAGE_PROCUREMENT_RECORD_NOT_FOUND: &str = "采购直连订单执行记录不存在，请刷新后核对";
pub(crate) fn deposit_permission_invalid() -> Error {
    Error::ValidationError("未知预存款动作".into())
}

pub(crate) fn evidence_blocked() -> Error {
    Error::BusinessLogicError("真实交易缺少原订单关联".into())
}

pub(crate) fn exact_message_conclusion_account_blocked() -> Error {
    Error::BusinessLogicError("资金账户仍有待核对项目，消息继续保留".into())
}

pub(crate) fn exact_message_conclusion_blocked() -> Error {
    Error::BusinessLogicError("本次消息资金交易仍待核实".into())
}

pub(crate) fn exact_message_conclusion_not_found() -> Error {
    Error::NotFound("资金账号不存在".into())
}

pub(crate) fn execution_stage_superseded_by_purchase_revision_id_conflict() -> Error {
    Error::ConflictError("已预检执行组或原预算已变化，请重新核验".into())
}

pub(crate) fn existing_resource_blocked() -> Error {
    Error::BusinessLogicError("原返款缺少使用关联".into())
}

pub(crate) fn from_inbox_blocked() -> Error {
    Error::BusinessLogicError("资金证据尚未解释为真实交易".into())
}

pub(crate) const IDENTITY_FACTS_PAYMENT_NOT_FOUND: &str = "我方付款主体不存在";
pub(crate) fn investigate_blocked() -> Error {
    Error::BusinessLogicError("消息尚未提供可精确关联的资金交易，继续调查".into())
}

pub(crate) fn list_pagination_scope_invalid() -> Error {
    Error::ValidationError("分页范围过大".into())
}

pub(crate) fn message_order_blocked() -> Error {
    Error::BusinessLogicError("资金消息缺少可核验原订单".into())
}

pub(crate) fn operation_trim_len_invalid() -> Error {
    Error::ValidationError("操作身份无效".into())
}

pub(crate) fn pagination_scope_invalid() -> Error {
    Error::ValidationError("分页范围无效".into())
}

pub(crate) fn payment_blocked() -> Error {
    Error::BusinessLogicError("请先登记该充值申请的实际银行付款".into())
}

pub(crate) fn payment_not_found() -> Error {
    Error::NotFound("付款申请不存在".into())
}

pub(crate) const PAYMENT_REQUIRED: &str = "预存款付款主体必须是有效的我方公司";
pub(crate) const PREDICATE_INVALID: &str = "预存款模型不支持该事实维度";
pub(crate) fn prepare_execution_funds_replacement_payment_not_found() -> Error {
    Error::NotFound("原付款申请不存在".into())
}

pub(crate) fn procurement_blocked() -> Error {
    Error::BusinessLogicError("扣款订单尚未与原采购执行组核实关联，请按账户未决资金证据登记".into())
}

pub(crate) fn procurement_effective_revision_changed() -> Error {
    Error::ConflictError("采购生效版本或执行组已变化".into())
}

pub(crate) fn procurement_not_found() -> Error {
    Error::NotFound("原采购执行组不存在".into())
}

pub(crate) fn procurement_payment_blocked() -> Error {
    Error::BusinessLogicError("执行采购不在原批准付款申请范围内".into())
}

pub(crate) fn procurement_record_not_found() -> Error {
    Error::NotFound("原采购执行记录不存在".into())
}

pub(crate) fn procurement_reservation_changed() -> Error {
    Error::ConflictError("原采购生效修订已变化，不能取得旧执行资金占用".into())
}

pub(crate) const PROCUREMENT_REVISION_NOT_FOUND: &str = "冻结采购版本不存在";
pub(crate) fn procurement_supplier_mismatch() -> Error {
    Error::BusinessLogicError("原批准采购主体、供应商或连接资金账号与预存款账户不一致".into())
}

pub(crate) fn purchase_order_not_found() -> Error {
    Error::NotFound("原采购单不存在".into())
}

pub(crate) fn query_account_owner_mismatch() -> Error {
    Error::Forbidden("资金查询能力与本地账户归属不一致".into())
}

pub(crate) fn query_missing() -> Error {
    Error::Internal("资金查询缺少原固定检查点".into())
}

pub(crate) fn query_pagination_invalid() -> Error {
    Error::ValidationError("资金查询窗口或分页上限无效".into())
}

pub(crate) fn read_blocked() -> Error {
    Error::BusinessLogicError("当前资金窗口已完成读取，请等待下一采样时点".into())
}

pub(crate) fn read_connection_owner_mismatch() -> Error {
    Error::Forbidden("资金读取账号与当前连接或财务账户归属不一致".into())
}

pub(crate) fn recharge_blocked() -> Error {
    Error::BusinessLogicError("充值缺少银行回单".into())
}

pub(crate) fn recharge_evidence_blocked() -> Error {
    Error::BusinessLogicError("原充值缺少银行流水关联".into())
}

pub(crate) fn recharge_evidence_not_found() -> Error {
    Error::NotFound("原充值批准依据不存在".into())
}

pub(crate) fn recharge_evidence_payment_not_found() -> Error {
    Error::NotFound("原充值银行付款不存在".into())
}

pub(crate) fn record_not_found() -> Error {
    Error::NotFound("原资金核对记录不存在".into())
}

pub(crate) fn request_blocked() -> Error {
    Error::BusinessLogicError("本执行组已有可能送达的原写请求，请先调查原资金结果".into())
}

pub(crate) fn request_code_unavailable() -> Error {
    Error::Internal("资金结案请求无法编码".into())
}

pub(crate) fn reservation_basis_not_found() -> Error {
    Error::NotFound("自动余额执行授权不存在".into())
}

pub(crate) const RESERVATION_CONNECTION_BLOCKED: &str = "原资金占用不属于当前连接账号";
pub(crate) fn reservation_connection_conflict() -> Error {
    Error::ConflictError("本执行组原占用不属于当前连接资金账户".into())
}

pub(crate) fn reservation_not_found() -> Error {
    Error::NotFound("原资金占用不存在".into())
}

pub(crate) fn reservation_procurement_mismatch() -> Error {
    Error::ConflictError("原资金占用与采购执行版本不一致".into())
}

pub(crate) fn restore_read_blocked() -> Error {
    Error::BusinessLogicError("原资金证据仍在恢复，暂不推进读取窗口".into())
}

pub(crate) fn result_blocked() -> Error {
    Error::BusinessLogicError("该消息未证明资金最终结果，继续保留原线索".into())
}

pub(crate) fn run_connection_connection_forbidden() -> Error {
    Error::Forbidden("资金能力不属于当前连接".into())
}

pub(crate) fn scope_out_of_range() -> Error {
    Error::ValidationError("资金窗口超出范围".into())
}

pub(crate) fn settle_debit_not_found() -> Error {
    Error::NotFound("原资金使用不存在".into())
}

pub(crate) const SOURCE_PROCUREMENT_MISMATCH: &str = "资金资格来源与冻结采购执行不一致";
pub(crate) const SUPPLIER_CONNECTION_NOT_FOUND: &str = "供应商连接不存在";
pub(crate) fn supplier_connection_not_found_owner_mismatch() -> Error {
    Error::NotFound("执行组供应商连接不存在或归属不符".into())
}

pub(crate) fn supplier_deposits_blocked() -> Error {
    Error::BusinessLogicError("充值缺少银行流水".into())
}

pub(crate) fn supplier_disallowed() -> Error {
    Error::BusinessLogicError("原供应商订单仍有待核对资金证据，不能替代执行".into())
}

pub(crate) fn supplier_fulfillment_not_found() -> Error {
    Error::NotFound("原供应商履约单不存在".into())
}

pub(crate) fn supplier_line_exceeded() -> Error {
    Error::BusinessLogicError("供应商资金明细超过本次分页上限".into())
}

pub(crate) fn supplier_line_failed() -> Error {
    Error::BusinessLogicError("供应商资金明细读取失败，原调查保持待核实".into())
}

pub(crate) fn supplier_line_unsupported() -> Error {
    Error::BusinessLogicError("当前供应商对接方式尚不支持资金明细查询，原消息已保留待人工核对".into())
}

pub(crate) const SUPPLIER_NOT_FOUND: &str = "供应商不存在";
pub(crate) fn supplier_query_blocked() -> Error {
    Error::BusinessLogicError("原消息供应商订单仍待查询".into())
}

pub(crate) fn supplier_read_failed() -> Error {
    Error::BusinessLogicError("供应商资金余额读取失败，未修改本地账本".into())
}

pub(crate) fn supplier_scope_blocked() -> Error {
    Error::BusinessLogicError("原供应商订单范围过大，需先完成人工资金核实".into())
}

pub(crate) fn sync_usage_payment_task_account_not_found() -> Error {
    Error::NotFound("原预存款账户不存在".into())
}

pub(crate) fn validate_bank_evidence_not_found() -> Error {
    Error::NotFound("银行回单不存在".into())
}

pub(crate) fn validate_bank_evidence_supplier_not_found() -> Error {
    Error::NotFound("供应商不存在".into())
}
