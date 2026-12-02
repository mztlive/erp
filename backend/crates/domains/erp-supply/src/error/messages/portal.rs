use crate::Error;

pub(crate) fn availability_submission_missing() -> Error {
    Error::Internal("申请缺少提交人".into())
}

pub(crate) fn before_status_conflict() -> Error {
    Error::ConflictError("已生效申请不得再次修改".into())
}

pub(crate) fn before_status_serde_json_conflict() -> Error {
    Error::ConflictError("待确认申请原稿不得改写".into())
}

pub(crate) fn command_receipt_corrupt() -> Error {
    Error::Internal("门户命令回执指纹损坏".into())
}

pub(crate) fn command_receipt_mismatch() -> Error {
    Error::Internal("门户命令回执身份不匹配".into())
}

pub(crate) fn command_receipt_owner_mismatch() -> Error {
    Error::Internal("门户命令回执供应商归属损坏".into())
}

pub(crate) fn command_receipt_required() -> Error {
    Error::Internal("门户命令回执必须与业务事实共用事务".into())
}

pub(crate) fn command_transaction_required() -> Error {
    Error::Internal("门户可供命令必须使用调用方事务".into())
}

pub(crate) fn confirmation_target_not_found() -> Error {
    Error::NotFound("供给不存在或无权查看".into())
}

pub(crate) fn decision_submission_staff_forbidden() -> Error {
    Error::Forbidden("仅内部人员可确认申请".into())
}

pub(crate) fn ensure_confirmation_failed() -> Error {
    Error::Internal("申请缺少冻结快照".into())
}

pub(crate) fn ensure_confirmation_staff_forbidden() -> Error {
    Error::Forbidden("仅内部人员可确认供给".into())
}

pub(crate) fn ensure_history_preserved_revision_changed() -> Error {
    Error::ConflictError("申请身份或版本已变化".into())
}

pub(crate) fn ensure_owned_revision_changed() -> Error {
    Error::ConflictError("申请版本已变化，请重新核对".into())
}

pub(crate) fn from_context_invalid() -> Error {
    Error::ValidationError("新建供给缺少首次报价内容，请让供应商重新核对并提交报价".into())
}

pub(crate) fn handle_conflict() -> Error {
    Error::ConflictError("申请已处理".into())
}

pub(crate) fn handle_withdraw_disallowed() -> Error {
    Error::ConflictError("申请已处理，不能撤回".into())
}

pub(crate) fn input_application_status_conflict() -> Error {
    Error::ConflictError("申请已不再等待确认".into())
}

pub(crate) fn matches_status_conflict() -> Error {
    Error::ConflictError("待确认或已生效申请不可修改".into())
}

pub(crate) fn offering_source_type_forbidden() -> Error {
    Error::Forbidden("自动同步的供给不能在门户修改，请在来源系统更新后重新同步".into())
}

pub(crate) fn ordering_identity_input_supplier_id_conflict() -> Error {
    Error::ConflictError("供给已经存在，请重新核对条款修订".into())
}

pub(crate) fn portal_command_receipt_corrupt() -> Error {
    Error::Internal("门户命令回执身份损坏".into())
}

pub(crate) fn prepare_quote_snapshot_invalid() -> Error {
    Error::ValidationError("首次报价内容不完整或已失效，请重新核对商品和供货条款后提交".into())
}

pub(crate) fn prepare_snapshot_invalid() -> Error {
    Error::ValidationError("申请目标无效".into())
}

pub(crate) fn prepare_snapshot_revision_conflict() -> Error {
    Error::ConflictError("供给版本已经变化，请重新核对".into())
}

pub(crate) fn quantity_unit_precision() -> Error {
    Error::ValidationError("可供数量与基础单位数量精度不一致".into())
}

pub(crate) fn record_changed() -> Error {
    Error::ConflictError("报价开放记录已变化".into())
}

pub(crate) fn restore_disallowed() -> Error {
    Error::BusinessLogicError("已停止供给不得通过再次报价恢复".into())
}

pub(crate) fn revision_changed() -> Error {
    Error::ConflictError("报价开放版本已变化".into())
}

pub(crate) fn revision_conflict() -> Error {
    Error::ConflictError("供给版本已经变化，请供应商重新核对并提交".into())
}

pub(crate) fn revision_must_be_positive() -> Error {
    Error::ValidationError("报价目标版本必须为正数".into())
}

pub(crate) fn sku_not_found() -> Error {
    Error::NotFound("SKU不存在或无报价资格".into())
}

pub(crate) fn sku_product_conflict() -> Error {
    Error::ConflictError("公司SKU、商品修订或基础单位已经变化，请重新核对报价并提交".into())
}

pub(crate) fn sku_supplier_conflict() -> Error {
    Error::ConflictError("供应商订货编码已关联其他SKU".into())
}

pub(crate) fn snapshot_kind_invalid() -> Error {
    Error::ValidationError("申请类型不可修改".into())
}

pub(crate) fn staff_changed() -> Error {
    Error::Forbidden("仅内部人员可变更报价开放".into())
}

pub(crate) fn staff_forbidden() -> Error {
    Error::Forbidden("仅内部人员可开放报价".into())
}

pub(crate) fn status_changed() -> Error {
    Error::ConflictError("可供状态已变化，请保留输入并重新核对".into())
}

pub(crate) fn status_not_found() -> Error {
    Error::NotFound("可供状态不存在".into())
}

pub(crate) fn status_revision_changed() -> Error {
    Error::ConflictError("申请状态或版本已变化".into())
}

pub(crate) fn submission_conflict() -> Error {
    Error::ConflictError("同一操作号已用于不同提交".into())
}

pub(crate) fn submission_delete_disallowed() -> Error {
    Error::ConflictError("申请提交及决定历史不得删除".into())
}

pub(crate) fn submission_disallowed() -> Error {
    Error::ConflictError("申请提交及决定历史不得改写".into())
}

pub(crate) fn submission_duplicate() -> Error {
    Error::ConflictError("申请不可重复提交".into())
}

pub(crate) fn submission_missing() -> Error {
    Error::Internal("申请缺少冻结提交".into())
}

pub(crate) fn submit_submission_conflict() -> Error {
    Error::ConflictError("提交次数超限".into())
}

pub(crate) fn supplier_id_base_is_deleted_not_found() -> Error {
    Error::NotFound("申请不存在或无权查看".into())
}

pub(crate) fn supplier_invalid() -> Error {
    Error::Forbidden("供应商门户身份无效".into())
}

pub(crate) fn supplier_submission_disallowed() -> Error {
    Error::ConflictError("审核时不能修改供应商已提交的内容，请退回供应商修改后重新提交".into())
}

pub(crate) fn task_invalid() -> Error {
    Error::ConflictError("申请任务身份无效".into())
}

pub(crate) fn task_revision_invalid() -> Error {
    Error::ValidationError("确认任务版本无效".into())
}

pub(crate) fn terms_failed() -> Error {
    Error::Internal("供给当前条款引用不属于该供给".into())
}

pub(crate) fn terms_missing() -> Error {
    Error::Internal("供给缺少当前条款".into())
}

pub(crate) fn terms_not_effective() -> Error {
    Error::BusinessLogicError("申请条款尚未生效或已经过期".into())
}

pub(crate) fn terms_not_found() -> Error {
    Error::Internal("供给当前条款不存在".into())
}

pub(crate) fn terms_revision_conflict() -> Error {
    Error::ConflictError("供给条款版本已经变化".into())
}

pub(crate) fn time_invalid() -> Error {
    Error::ValidationError("可供实际填报时间无效或位于未来".into())
}

pub(crate) fn unit_disallowed() -> Error {
    Error::ValidationError("原始包装单位价不能为负".into())
}

pub(crate) fn unit_quantity_precision() -> Error {
    Error::ValidationError("基础单位数量精度无效".into())
}

pub(crate) fn unit_quantity_precision_mismatch() -> Error {
    Error::ValidationError("集采起订量与基础单位数量精度不一致".into())
}

pub(crate) fn validate_portal_quantities_invalid() -> Error {
    Error::ValidationError("集采起订量不能为空".into())
}

pub(crate) fn write_transaction_required() -> Error {
    Error::Internal("门户正式供给写入必须使用调用方事务".into())
}
