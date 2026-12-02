use crate::Error;

pub(crate) fn api_supplier_not_found() -> Error {
    Error::NotFound("API 供应商不存在".into())
}

pub(crate) fn apply_connection_changed() -> Error {
    Error::ConflictError("连接身份已变化，请刷新后重试".into())
}

pub(crate) fn batch_duplicate() -> Error {
    Error::ValidationError("同一批次存在重复的供给，请合并后提交".into())
}

pub(crate) fn catalog_configuration_not_configured() -> Error {
    Error::BusinessLogicError("目录网关未配置".into())
}

pub(crate) fn command_failed() -> Error {
    Error::Internal("引用命令分派错误".into())
}

pub(crate) fn connection_changed() -> Error {
    Error::ConflictError("连接已变化，请刷新后重试".into())
}

pub(crate) fn end_task_conflict() -> Error {
    Error::ConflictError("未结束同步任务过多，请联系管理员".into())
}

pub(crate) const PRODUCT_BLOCKED: &str = "公司商品未启用";
pub(crate) fn product_invalid() -> Error {
    Error::BusinessLogicError("公司商品当前修订无效".into())
}

pub(crate) fn product_missing() -> Error {
    Error::BusinessLogicError("公司商品缺少当前正式修订".into())
}

pub(crate) const PRODUCT_NOT_FOUND: &str = "公司商品不存在";
pub(crate) fn product_read_required() -> Error {
    Error::Internal("商品身份核对读取必须使用快照事务".into())
}

pub(crate) fn product_restore_disallowed() -> Error {
    Error::BusinessLogicError("公司商品已停用，不能恢复自动使用".into())
}

pub(crate) fn product_task_conflict() -> Error {
    Error::ConflictError("已有商品同步任务正在运行，请等待完成".into())
}

pub(crate) fn product_unit_blocked() -> Error {
    Error::BusinessLogicError("公司商品单位已停用".into())
}

pub(crate) fn product_unit_not_found() -> Error {
    Error::NotFound("公司商品单位不存在".into())
}

pub(crate) fn quote_target_product_not_found() -> Error {
    Error::NotFound("公司商品不存在".into())
}

pub(crate) fn request_code_unavailable() -> Error {
    Error::ValidationError("核对请求无法编码".into())
}

pub(crate) fn review_sku_content_sku_missing() -> Error {
    Error::ConflictError("公司SKU缺少当前资料".into())
}

pub(crate) fn role_connection_disallowed() -> Error {
    Error::Forbidden("当前角色不能执行该连接治理动作".into())
}

pub(crate) fn row_row_id_trim_invalid() -> Error {
    Error::ValidationError("行标识为空或重复".into())
}

pub(crate) fn selection_invalid() -> Error {
    Error::ValidationError("每批请选择 1–100 行".into())
}

pub(crate) fn serialization_result_failed() -> Error {
    Error::Internal("序列化供给结果失败".into())
}

pub(crate) fn sku_invalid() -> Error {
    Error::BusinessLogicError("公司SKU当前修订无效".into())
}

pub(crate) const SKU_IS_ACTIVE_BLOCKED: &str = "公司 SKU 未启用";
pub(crate) fn sku_mismatch() -> Error {
    Error::ConflictError("当前公司SKU关联不一致或已停用".into())
}

pub(crate) fn sku_missing() -> Error {
    Error::BusinessLogicError("公司SKU缺少当前正式修订".into())
}

pub(crate) const SKU_NOT_FOUND: &str = "公司 SKU 不存在";
pub(crate) fn sku_product_invalid() -> Error {
    Error::BusinessLogicError("公司SKU或所属商品未启用或引用无效".into())
}

pub(crate) fn sku_source_mismatch() -> Error {
    Error::ConflictError("来源条码与公司 SKU 条码不一致，请先核对商品条码，不能按文案变化恢复供给".into())
}

pub(crate) fn sku_unit_not_found() -> Error {
    Error::BusinessLogicError("SKU基础单位不存在或已停用".into())
}

pub(crate) fn source_conflict() -> Error {
    Error::ConflictError("同一操作号已经用于其他来源核对".into())
}

pub(crate) fn source_revision_changed() -> Error {
    Error::ConflictError("供应停止来源版本已变化，请刷新后重试".into())
}

pub(crate) fn source_selection_incomplete() -> Error {
    Error::BusinessLogicError("当前来源尚未完成选品".into())
}

pub(crate) fn specification_not_found() -> Error {
    Error::NotFound("公司规格资料不存在".into())
}

pub(crate) fn status_revision_missing() -> Error {
    Error::ValidationError("缺少可供状态版本，请刷新供给列表".into())
}

pub(crate) fn submission_conflict() -> Error {
    Error::ConflictError("这次操作已用于提交其他内容，请核对原操作结果后再发起新的操作".into())
}

pub(crate) fn submission_empty() -> Error {
    Error::ValidationError("提交标识为空或重复，请重新打开配置".into())
}

pub(crate) fn submission_task_already_submitted() -> Error {
    Error::Internal("已提交任务结果不存在".into())
}

pub(crate) fn submission_task_result_already_submitted() -> Error {
    Error::Internal("已提交供应停止任务结果不完整".into())
}

pub(crate) fn supplier_connection_not_configured() -> Error {
    Error::BusinessLogicError("供应商连接检查未配置".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商供给不存在".into())
}

pub(crate) fn supplier_product_blocked() -> Error {
    Error::BusinessLogicError("当前供应商尚未开通商品同步，请联系管理员核对连接功能".into())
}

pub(crate) fn supplier_unsupported() -> Error {
    Error::BusinessLogicError("当前供应商不支持自动下单，请联系管理员核对已开通的订货方式".into())
}

pub(crate) fn task_blocked() -> Error {
    Error::BusinessLogicError("当前任务不是已注册的供应停止核对任务".into())
}

pub(crate) fn task_conflict() -> Error {
    Error::ConflictError("同一操作号已用于其它供应停止任务".into())
}

pub(crate) fn task_end_already_ended() -> Error {
    Error::ConflictError("供应停止任务已结束，请刷新后查看".into())
}

pub(crate) fn task_mismatch() -> Error {
    Error::ValidationError("路径供给 ID 与任务决定不一致".into())
}

pub(crate) fn task_not_found() -> Error {
    Error::NotFound("供应停止任务不存在".into())
}

pub(crate) fn task_receipt_invalid() -> Error {
    Error::Internal("供应停止任务回执类型非法".into())
}

pub(crate) fn task_source_required() -> Error {
    Error::ValidationError("任务 ID 与来源版本不能为空".into())
}

pub(crate) fn task_update_conflict() -> Error {
    Error::ConflictError("当前任务已有更新版本，请刷新核对后再试".into())
}
