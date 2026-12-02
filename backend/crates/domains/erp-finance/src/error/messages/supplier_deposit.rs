use crate::Error;

pub(crate) fn account_account_not_found() -> Error {
    Error::NotFound("预存款账户不存在".into())
}

pub(crate) const ACCOUNT_BASE_ID_INVALID: &str = "本次消息资金交易尚未形成可追溯结论";
pub(crate) fn account_batch_missing() -> Error {
    Error::NotFound("原到账交易缺少同账户真实充值批次".into())
}

pub(crate) fn account_blocked() -> Error {
    Error::BusinessLogicError("预存款账户停用或资金待对账".into())
}

pub(crate) fn account_changed() -> Error {
    Error::BusinessLogicError("对账凭证已变化或账户流水、账面及可用额度不一致，请刷新后重试".into())
}

pub(crate) fn account_conflict() -> Error {
    Error::ConflictError("账户正在补查资金，请稍后按原操作重试核验".into())
}

pub(crate) const ACCOUNT_INVALID: &str = "平衡核对早于账户最后资金风险，请重新核实后办理结案";
pub(crate) fn account_mismatch() -> Error {
    Error::ConflictError("原预存款扣款、账户和使用不一致".into())
}

pub(crate) fn account_not_found() -> Error {
    Error::NotFound("充值申请不存在或不属于当前资金账户".into())
}

pub(crate) const ACCOUNT_OWNER_MISMATCH: &str = "资金摘要账户或执行组归属不一致";
pub(crate) fn account_record_missing() -> Error {
    Error::NotFound("原扣款缺少同账户真实使用记录".into())
}

pub(crate) fn account_reservation_blocked() -> Error {
    Error::BusinessLogicError("预存款账户资格变化或原占用不足".into())
}

pub(crate) fn account_reservation_overflow() -> Error {
    Error::BusinessLogicError("账户占用重建金额溢出".into())
}

pub(crate) const ACCOUNT_SCOPE_INVALID: &str = "结案须引用同账户、覆盖原范围且无未决项的后续平衡核对";
pub(crate) const ACCOUNT_TIME_OUT_OF_RANGE: &str = "历史账户资金风险时间越界";
pub(crate) fn actor_missing() -> Error {
    Error::ValidationError("释放操作人缺失或历史释放次数超限".into())
}

pub(crate) fn actor_trim_invalid() -> Error {
    Error::ValidationError("到账核验人不能为空".into())
}

pub(crate) fn actor_trim_len_invalid() -> Error {
    Error::ValidationError("资金执行身份无效".into())
}

pub(crate) const ADVANCE_QUERY_INVALID: &str = "资金查询页数超限";
pub(crate) const AMOUNT_BATCH_EXCEEDED: &str = "使用金额超过批次原占用";
pub(crate) const AMOUNT_BATCH_RESERVATION_EXCEEDED: &str = "释放金额超过批次占用";
pub(crate) const AMOUNT_MUST_BE_POSITIVE: &str = "预存款金额必须大于零";
pub(crate) const AMOUNT_OVERFLOW: &str = "预存款金额溢出";
pub(crate) fn amount_required() -> Error {
    Error::ValidationError("真实资金交易必须有正金额、稳定交易、原单、证据和核验人".into())
}

pub(crate) const AMOUNT_RESERVATION_EXCEEDED: &str = "释放金额超过原预存款占用";
pub(crate) fn amount_source_mismatch() -> Error {
    Error::ConflictError("使用金额与来源扣款不一致".into())
}

pub(crate) fn applied_funds_usage_not_found() -> Error {
    Error::NotFound("真实资金使用不存在或归属不一致".into())
}

pub(crate) const APPLY_INVALID: &str = "财务应用类型与原资金交易方向不一致";
pub(crate) fn approval_missing() -> Error {
    Error::Internal("已批准充值缺少审批依据".into())
}

pub(crate) fn approval_record_mismatch() -> Error {
    Error::BusinessLogicError("充值用途、审批记录、银行付款、主体或到账金额不一致，请核对后重试".into())
}

pub(crate) fn assert_funds_lease_conflict() -> Error {
    Error::ConflictError("账号资金调查持有权不存在".into())
}

pub(crate) const AUTHORIZATION_INVALID: &str = "自动余额授权缺失或额度不足，请指定出纳执行余额方式";
pub(crate) fn authorization_valid_from_valid_until_invalid() -> Error {
    Error::ValidationError("财务授权须有完整身份、期限及有效限额".into())
}

pub(crate) fn basis_covered_until_last_external_fact_at_blocked() -> Error {
    Error::BusinessLogicError("资金核对早于原订单最终事实，请补查至最新终态之后".into())
}

pub(crate) fn batch_account_mismatch() -> Error {
    Error::ConflictError("返款批次与原资金账户不一致".into())
}

pub(crate) const BATCH_BLOCKED: &str = "到账批次可分配额度不足";
pub(crate) const BATCH_EXCEEDED: &str = "返款超过原批次使用";
pub(crate) const BATCH_FAILED: &str = "充值批次余额异常";
pub(crate) const BATCH_INVALID: &str = "充值批次可用额度不足";
pub(crate) fn batch_not_found() -> Error {
    Error::NotFound("原扣款充值批次不存在".into())
}

pub(crate) const BATCH_RESERVATION_MISMATCH: &str = "原执行资金批次使用与占用消耗不一致，不能替代执行";
pub(crate) fn batch_source_mismatch() -> Error {
    Error::ConflictError("到账批次与来源交易不一致".into())
}

pub(crate) const BINDING_NOT_BOUND: &str = "人工余额执行尚未绑定原执行组全额预算";
pub(crate) const BINDING_PAYMENT_INVALID: &str = "人工余额执行须绑定有效付款任务版本";
pub(crate) const BODY_ENCRYPTED_TRIM_LEN_INVALID: &str = "资金原始证据须有有界密文归档";
pub(crate) const CLEAR_EXPOSURE_RECORD_INVALID: &str = "已确认的风险解除记录不可覆盖";
pub(crate) fn code_unavailable() -> Error {
    Error::Internal("预存款载荷无法编码".into())
}

pub(crate) fn command_receipt_missing() -> Error {
    Error::Internal("风险释放缺少原命令回执".into())
}

pub(crate) const COMMITTED_AMOUNT_ZERO_TOTAL_INVALID: &str = "预存款自动执行累计授权额度不足";
pub(crate) fn consume_batches_reservation_batch_failed() -> Error {
    Error::Internal("资金占用批次不守恒".into())
}

pub(crate) const ENSURE_LEDGER_MATCH_INVALID: &str = "未解释观察不能匹配正式资金流水";
pub(crate) const ENSURE_MESSAGE_CONCLUSION_INVALID: &str = "本次消息与资金交易、方向或订单不一致";
pub(crate) fn ensure_release_cutoff_not_found() -> Error {
    Error::NotFound("原资金使用缺少真实流水".into())
}

pub(crate) const ENSURE_REVIEW_COVERAGE_INVALID: &str = "未解释资金不能以平衡余额替代原交易核验";
pub(crate) fn ensure_version_record_changed() -> Error {
    Error::ConflictError("财务记录已变化，请刷新后重新核对".into())
}

pub(crate) fn entry_account_id_basis_blocked() -> Error {
    Error::BusinessLogicError("资金核对未覆盖原执行全部扣款或返款".into())
}

pub(crate) fn execution_coverage_blocked() -> Error {
    Error::BusinessLogicError("执行组资金合计溢出".into())
}

pub(crate) fn execution_coverage_not_found() -> Error {
    Error::NotFound("财务余额执行授权不存在".into())
}

pub(crate) fn existing_identity_normalized_conflict() -> Error {
    Error::ConflictError("同一开户操作不能更换资金归属".into())
}

pub(crate) fn expected_actual_conflict() -> Error {
    Error::ConflictError("同一预存款操作身份不能用于不同内容".into())
}

pub(crate) const EXPIRATION_INVALID: &str = "资金调查持有期限越界";
pub(crate) const EXPOSURE_RELEASED_AMOUNT_ZERO_INVALID: &str = "预存款执行已有发送或释放事实，请查询原结果";
pub(crate) fn fence_execution_qualification_not_found() -> Error {
    Error::NotFound("原资金授权不存在".into())
}

pub(crate) fn fill_usage_ledger_write_off_payable_not_found() -> Error {
    Error::NotFound("原核销应付分录不存在".into())
}

pub(crate) fn fingerprint_candidate_existing_conflict() -> Error {
    Error::ConflictError("同一对账操作不能用于不同证据".into())
}

pub(crate) const FROM_RECORDS_RESERVATION_MISSING: &str = "资金摘要缺少原执行组占用";
pub(crate) const FUNDS_EVIDENCE_INVALID: &str = "资金观察尚未解释为稳定交易";
pub(crate) fn funds_inbox_not_found() -> Error {
    Error::NotFound("原资金证据不存在".into())
}

pub(crate) const HANDLE_DISALLOWED: &str = "不能释放其他资金调查处理者的持有权";
pub(crate) const HANDLE_EXPIRED: &str = "资金调查持有权已过期或已由其他处理者接管";
pub(crate) const HANDLE_INVALID: &str = "资金调查处理者身份无效";
pub(crate) const IDENTITY_INVALID: &str = "资金证据稳定身份或引用无效";
pub(crate) fn latest_latest_reservation_funds_time_db_blocked() -> Error {
    Error::BusinessLogicError("资金核对未覆盖最后一笔原执行扣款或返款".into())
}

pub(crate) const LIMIT_LIMIT_EXCEEDED: &str = "资金证据页超过上限或无法证明游标继续推进";
pub(crate) fn local_balance_record_local_balance_at_cutoff_conflict() -> Error {
    Error::ConflictError("本地资金流水与填写的截止余额不一致，请重新核对".into())
}

pub(crate) const MANUAL_INVALID: &str = "人工授权期限越界";
pub(crate) fn operation_trim_len_invalid() -> Error {
    Error::ValidationError("预存款操作身份无效".into())
}

pub(crate) const PAYABLE_WRITE_OFF_INVALID: &str = "正式应付分录的核销或抵销金额不守恒";
pub(crate) fn payment_amount_blocked() -> Error {
    Error::BusinessLogicError("充值未批准或付款金额、供应商不符".into())
}

pub(crate) fn payment_conflict() -> Error {
    Error::ConflictError("该充值申请已登记另一笔银行付款，请查询原结果".into())
}

pub(crate) const PAYMENT_END_ALREADY_ENDED: &str = "原余额付款申请尚未批准或已结束";
pub(crate) fn payment_incomplete() -> Error {
    Error::BusinessLogicError("充值申请尚未完成银行付款或到账凭证不符，请核对后重试".into())
}

pub(crate) const PAYMENT_INVALID: &str = "本执行组存在多个合格余额付款申请，请指定出纳明确选择";
pub(crate) const PAYMENT_MISSING: &str = "本执行组缺少全额已批准余额付款申请，请先完成付款审批或指定出纳处理";
pub(crate) fn payment_not_found() -> Error {
    Error::NotFound("充值银行付款不存在".into())
}

pub(crate) const PAYMENT_PROCUREMENT_AMOUNT_MISSING: &str = "原付款申请缺少本采购批准金额";
pub(crate) const PAYMENT_PROCUREMENT_INVALID: &str = "原余额付款申请不包含本采购生效修订";
pub(crate) const PAYMENT_PROCUREMENT_MISMATCH: &str = "原付款批准采购版本与资金占用不一致";
pub(crate) const PAYMENT_PROCUREMENT_MISSING: &str = "原付款申请缺少执行采购";
pub(crate) fn payment_record_missing() -> Error {
    Error::Internal("原充值付款记录缺失".into())
}

pub(crate) fn payment_reservation_conflict() -> Error {
    Error::ConflictError("原付款申请占用或采购应付余额不足".into())
}

pub(crate) const PAYMENT_RESERVATION_MISSING: &str = "原付款申请缺少本执行组资金占用";
pub(crate) fn payment_source_disallowed() -> Error {
    Error::ConflictError("该银行流水已形成付款，不能再次登记充值现金来源".into())
}

pub(crate) const PREVIOUS_OPERATION_KEY_RESOLUTION_INVALID: &str =
    "原资金结案凭证不可覆盖，请先查询原办理结果";
pub(crate) fn procurement_changed() -> Error {
    Error::BusinessLogicError("采购修订或批准预算已变化，请核实原资金执行".into())
}

pub(crate) const PROCUREMENT_DISALLOWED: &str = "人工余额执行不得扩展为跨采购或多次自动使用授权";
pub(crate) fn procurement_exceeded() -> Error {
    Error::ConflictError("返款冲回超过原采购净已付".into())
}

pub(crate) fn procurement_payable_not_found() -> Error {
    Error::NotFound("原采购应付账户不存在".into())
}

pub(crate) fn procurement_payment_not_found() -> Error {
    Error::NotFound("采购付款申请不存在".into())
}

pub(crate) const PROCUREMENT_WRITE_OFF_INVALID: &str = "原批准采购的正式开放分录不足，真实扣款保留待核销";
pub(crate) const PRODUCT_FREIGHT_AMOUNT_DISALLOWED: &str = "批准商品和运费金额不得为负数";
pub(crate) const PRODUCT_FREIGHT_DISALLOWED: &str = "执行组批准商品及运费不得为负数";
pub(crate) fn query_handle_conflict() -> Error {
    Error::ConflictError("资金查询检查点已被其他处理者推进".into())
}

pub(crate) const QUERY_INVALID: &str = "资金查询游标无效";
pub(crate) fn query_mismatch() -> Error {
    Error::ConflictError("原资金查询窗口或账号身份不一致".into())
}

pub(crate) fn query_not_found() -> Error {
    Error::NotFound("原资金查询检查点不存在".into())
}

pub(crate) fn query_read_blocked() -> Error {
    Error::BusinessLogicError("资金查询尚未完整读取固定窗口".into())
}

pub(crate) const QUERY_READ_DISALLOWED: &str = "资金查询窗口不能跳过未读取范围或倒退完成范围";
pub(crate) const QUERY_REQUIRED: &str = "资金查询必须继承原固定窗口及游标";
pub(crate) const RANGE_TIME_INVALID: &str = "资金调查窗口起止时间无效";
pub(crate) fn receipt_batch_missing() -> Error {
    Error::Internal("原充值回执缺少到账批次".into())
}

pub(crate) fn receipt_record_missing() -> Error {
    Error::Internal("扣款回执缺少原使用记录".into())
}

pub(crate) fn receipt_verification_as_ref_conflict() -> Error {
    Error::ConflictError("同一风险解除操作不可更换原核验凭证，请刷新后重试".into())
}

pub(crate) fn record_account_not_found() -> Error {
    Error::NotFound("核对记录不存在或不属于当前资金账户".into())
}

pub(crate) const RECORD_AMOUNT_INVALID: &str =
    "当前对账记录早于最新资金风险或未覆盖全部金额，请重新核对后再操作";
pub(crate) fn record_changed() -> Error {
    Error::ConflictError("原资金记录已变化，请刷新后核对".into())
}

pub(crate) const RECORD_INVALID: &str = "历史结案记录不完整，请先核实原凭证";
pub(crate) const RECORD_RETURN_WRITE_OFF_EXCEEDED: &str = "预存款返款或冲回超过原使用及核销";
pub(crate) fn release_reservation_payment_not_found() -> Error {
    Error::NotFound("原付款申请不存在".into())
}

pub(crate) fn reservation_account_not_found() -> Error {
    Error::NotFound("原资金占用不属于当前账户".into())
}

pub(crate) const RESERVATION_AMOUNT_INVALID: &str = "预存款占用金额不守恒";
pub(crate) const RESERVATION_AMOUNT_OWNER_MISMATCH: &str = "扣款归属占用金额无效";
pub(crate) fn reservation_batch_account_missing() -> Error {
    Error::Internal("原占用批次缺失或跨账户".into())
}

pub(crate) fn reservation_batch_amount_failed() -> Error {
    Error::Internal("原占用批次金额不守恒".into())
}

pub(crate) fn reservation_batch_failed() -> Error {
    Error::Internal("原占用批次跨资金账号".into())
}

pub(crate) fn reservation_batch_missing() -> Error {
    Error::Internal("原占用充值批次缺失".into())
}

pub(crate) fn reservation_blocked() -> Error {
    Error::BusinessLogicError("本执行组资金占用和已核实扣款不足".into())
}

pub(crate) const RESERVATION_DISALLOWED: &str = "自动余额占用不能借用其他账号或人工执行授权";
pub(crate) const RESERVATION_EXCEEDED: &str = "扣款超过执行组剩余占用";
pub(crate) const RESERVATION_INVALID: &str = "原占用没有待释放余额";
pub(crate) fn reservation_missing() -> Error {
    Error::BusinessLogicError("余额待占用：本执行组尚无专属资金保障".into())
}

pub(crate) fn reservation_not_found() -> Error {
    Error::NotFound("原预存款占用不存在".into())
}

pub(crate) const RESERVATION_OWNER_MISMATCH: &str =
    "重新核验的对账凭证、资金流水或原占用归属不一致，请核对后重试";
pub(crate) const RESERVATION_RESTRICTED: &str = "人工余额执行只能占用原执行组全额预算";
pub(crate) fn reservation_start_blocked() -> Error {
    Error::BusinessLogicError("资金核对未覆盖原占用开始后的完整风险范围".into())
}

pub(crate) fn reservation_start_out_of_range() -> Error {
    Error::ValidationError("原资金占用开始时间越界".into())
}

pub(crate) const RESERVE_ACCOUNT_INVALID: &str = "预存款账户停用、待对账或可用余额不足";
pub(crate) const RESOLVE_REVIEWED_RECORD_INVALID: &str = "原资金证据不是可重新匹配的待核验记录";
pub(crate) const RESOURCE_INVALID: &str = "原资金证据已应用到另一资源";
pub(crate) fn restore_blocked() -> Error {
    Error::BusinessLogicError("上页资金交易尚待核实应用，须先恢复原证据".into())
}

pub(crate) fn restore_payment_unavailable() -> Error {
    Error::ConflictError("无法恢复原付款申请批准额度".into())
}

pub(crate) const RESTORE_QUERY_DISALLOWED: &str = "须先恢复原资金固定窗口，不能另起查询游标";
pub(crate) const RESULT_AMOUNT_EXCEEDED: &str = "外部结果待核实或释放金额超过原占用";
pub(crate) const RETURN_SETTLEMENT_AMOUNT_WRITE_OFF_INVALID: &str = "原预存款核销冲回不守恒";
pub(crate) fn review_recovery_blocked() -> Error {
    Error::BusinessLogicError("原待核验资金尚未匹配真实到账、扣款或返款流水".into())
}

pub(crate) fn reviewed_resource_blocked() -> Error {
    Error::BusinessLogicError("充值冲正不能替代原到账交易结案".into())
}

pub(crate) fn reviewed_resource_not_found() -> Error {
    Error::NotFound("原返款缺少真实使用关联".into())
}

pub(crate) const REVISION_LIMIT_INVALID: &str = "资金调查持有版本已达上限";
pub(crate) fn revoke_authorization_not_found() -> Error {
    Error::NotFound("财务授权不存在".into())
}

pub(crate) fn rows_len_checkpoint_failed() -> Error {
    Error::Internal("资金检查点缺少原已收件证据".into())
}

pub(crate) fn save_unavailable() -> Error {
    Error::BusinessLogicError("当前无法安全保存预存款资金变动，请稍后重试".into())
}

pub(crate) fn scan_key_trim_len_invalid() -> Error {
    Error::ValidationError("资金窗口身份无效".into())
}

pub(crate) const SCOPE_MISSING: &str = "预存款自动执行授权缺失、失效或超出范围";
pub(crate) const SCOPE_OUT_OF_RANGE: &str = "预存款自动执行授权已失效或超出范围";
pub(crate) fn settle_verified_usage_not_found() -> Error {
    Error::NotFound("已核实预存款使用不存在".into())
}

pub(crate) fn settle_verified_usage_write_off_invalid() -> Error {
    Error::ValidationError("自动核销原操作身份无效".into())
}

pub(crate) const SOURCE_AMOUNT_MISSING: &str = "实际扣款缺少完整原资金来源或使用金额不守恒";
pub(crate) const SOURCE_MISMATCH: &str = "正式资金流水与原来源交易不一致";
pub(crate) const STAFF_INVALID: &str = "充值申请需由另一位财务人员批准";
pub(crate) const STATE_INVALID: &str = "待核对资金证据不能自动应用";
pub(crate) fn supplier_blocked() -> Error {
    Error::BusinessLogicError("返款未关联原扣款供应商订单".into())
}

pub(crate) fn supplier_deposit_blocked() -> Error {
    Error::BusinessLogicError("未明资金仍需补充有效交易流水与记账凭证，请核对后重试".into())
}

pub(crate) const SUPPLIER_INVALID: &str = "原供应商资金仍可能扣款或冻结，请先核实原结果，不能按取消状态释放";
pub(crate) const SUPPLIER_PROCUREMENT_DISALLOWED: &str = "原供应商资金仍待核对，不能替代采购执行";
pub(crate) const SUPPLIER_WRITE_OFF_DISALLOWED: &str = "原供应商扣款或核销尚未全部返还冲回，不能替代采购执行";
pub(crate) fn terms_disallowed() -> Error {
    Error::ConflictError("同一授权操作不能用于不同条款".into())
}

pub(crate) const TIME_OUT_OF_RANGE: &str = "原资金风险时间越界";
pub(crate) fn time_scope_invalid() -> Error {
    Error::ValidationError("对账时间范围或证据不完整".into())
}

pub(crate) const TTL_SECS_INVALID: &str = "资金调查持有期限须为1至900秒";
pub(crate) const USAGE_ACCOUNT_ID_RESERVATION_ID_INVALID: &str = "原执行资金使用归属不一致";
pub(crate) fn usage_debit_not_found() -> Error {
    Error::NotFound("原预存款扣款流水不存在".into())
}

pub(crate) fn usage_not_found() -> Error {
    Error::NotFound("原预存款使用不存在".into())
}

pub(crate) const USAGE_RESERVATION_ID_RESERVATION_INVALID: &str = "资金使用不属于当前执行组";
pub(crate) const VALIDATE_DEPOSIT_ACTOR_INVALID: &str = "资金核验人身份无效";
pub(crate) const VALIDATE_RECORDS_WRITE_OFF_PAYABLE_DUPLICATE: &str = "自动核销抵销重复或不属于候选应付分录";
pub(crate) const VALUE_LEN_BYTES_INVALID: &str = "资金业务代码须为有界脱敏代码";
pub(crate) const VALUE_TRIM_LEN_INVALID: &str = "资金交易必须关联有效的交易流水、原单据及到账核验凭证";
pub(crate) const VERIFIED_RELEASE_AMOUNT_BATCH_INVALID: &str = "原执行批次、扣款或返款尚不满足风险释放条件";
pub(crate) const VERIFIED_RELEASE_AMOUNT_RESERVATION_INVALID: &str = "风险核实的资金使用不属于原占用";
pub(crate) fn verify_funds_application_account_mismatch() -> Error {
    Error::ConflictError("账户返款与原使用关联不一致".into())
}

pub(crate) fn verify_funds_application_account_not_found() -> Error {
    Error::NotFound("真实账户返款流水不存在".into())
}

pub(crate) fn verify_funds_application_blocked() -> Error {
    Error::BusinessLogicError("未解释观察不能登记资金应用".into())
}

pub(crate) fn verify_funds_application_not_found() -> Error {
    Error::NotFound("真实扣款流水不存在".into())
}

pub(crate) fn verify_funds_recharge_batch_not_found() -> Error {
    Error::NotFound("真实到账批次不存在".into())
}

pub(crate) const WRITE_OFF_AMOUNT_EXCEEDED: &str =
    "自动核销金额超过该采购单已批准的专款可用额度，请核对后重试";
pub(crate) const WRITE_OFF_EXCEEDED: &str = "自动核销分录超过一百条，请核对原资金使用";
pub(crate) const WRITE_OFF_INCOMPLETE: &str = "原执行实际资金尚未完成核销或返款冲回";
pub(crate) const WRITE_OFF_INVALID: &str = "原执行资金使用或核销不守恒";
pub(crate) const WRITE_OFF_MISMATCH: &str = "预存款使用净核销与正式分配不一致";
pub(crate) const WRITE_OFF_PAYABLE_DUPLICATE: &str = "自动核销分配重复或不属于候选应付分录";
pub(crate) const WRITE_OFF_PAYABLE_EXCEEDED: &str = "预存款核销超过原应付分录的正式开放余额";
pub(crate) const WRITE_OFF_PAYABLE_INVALID: &str = "一次预存款核销须包含1至100条应付分配";
pub(crate) const WRITE_OFF_PAYABLE_NOT_FOUND: &str = "原核销应付分录不存在";
pub(crate) const WRITE_OFF_PAYMENT_INVALID: &str = "自动核销不属于原批准付款申请及执行组";
pub(crate) const WRITE_OFF_PAYMENT_MISMATCH: &str = "预存款核销与原付款主体、供应商、采购或修订不一致";
pub(crate) const WRITE_OFF_PROCUREMENT_MISSING: &str = "核销分录不属于原采购账户或缺少增加应付来源修订";
pub(crate) const WRITE_OFF_PROCUREMENT_REQUIRED: &str = "自动核销候选必须为本采购的唯一正式增加分录";
pub(crate) const WRITE_OFF_RECORD_EXCEEDED: &str = "预存款正式核销超过真实扣款或缺少分配记录";
pub(crate) const WRITE_OFF_RECORD_MISMATCH: &str = "自动核销操作与原资金使用记录不一致，请刷新后核对";
pub(crate) const WRITE_OFF_SOURCE_MISMATCH: &str = "核销资金使用来源不一致";
