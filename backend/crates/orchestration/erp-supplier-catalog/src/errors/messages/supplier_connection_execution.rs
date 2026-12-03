use crate::Error;

pub(crate) fn api_catalog_mismatch() -> Error {
    Error::ConflictError("目录与正式API供给来源不一致".into())
}

pub(crate) fn assignee_organization_missing() -> Error {
    Error::ValidationError("处理人缺少有效内部组织".into())
}

pub(crate) fn catalog_mismatch() -> Error {
    Error::ConflictError("目录池完成证据与本页检查点不一致".into())
}

pub(crate) fn catalog_not_found() -> Error {
    Error::NotFound("目录同步检查点不存在".into())
}

pub(crate) fn catalog_read_missing() -> Error {
    Error::ConflictError("目录池缺少完整读取时点".into())
}

pub(crate) fn catalog_source_owner_mismatch() -> Error {
    Error::ConflictError("目录池成员与来源供应商归属不一致".into())
}

pub(crate) fn catalog_supplier_owner_mismatch() -> Error {
    Error::ConflictError("目录池扫描供应商归属已变化".into())
}

pub(crate) fn catalog_task_disallowed() -> Error {
    Error::ConflictError("目录同步任务已停止，不能继续撤回来源".into())
}

pub(crate) fn catalog_task_missing() -> Error {
    Error::BusinessLogicError("目录同步任务缺少关联的供应商连接，请重新发起同步".into())
}

pub(crate) fn catalog_task_not_found() -> Error {
    Error::NotFound("目录同步任务不存在".into())
}

pub(crate) fn configuration_mapping_changed() -> Error {
    Error::ConflictError("同步配置、映射或检查点格式已变化，请重新同步".into())
}

pub(crate) fn connection_not_found() -> Error {
    Error::NotFound("连接不存在".into())
}

pub(crate) fn connection_task_not_found() -> Error {
    Error::NotFound("连接后台任务不存在".into())
}

pub(crate) fn finish_catalog_job_record_not_found() -> Error {
    Error::NotFound("同步记录不存在".into())
}

pub(crate) fn handle_conflict() -> Error {
    Error::ConflictError("同步页面已被处理".into())
}

pub(crate) fn heartbeat_catalog_job_task_not_found() -> Error {
    Error::NotFound("同步任务不存在".into())
}

pub(crate) fn product_catalog_forbidden() -> Error {
    Error::Forbidden("商品补查需要先取得目录采集授权".into())
}

pub(crate) fn product_connection_changed() -> Error {
    Error::ConflictError("商品补查期间连接配置已变化".into())
}

pub(crate) fn product_forbidden() -> Error {
    Error::Forbidden("商品采集授权人已失效，请重新授权同步".into())
}

pub(crate) fn product_scope_disallowed() -> Error {
    Error::ConflictError("商品池范围未完整闭合，不能执行缺项核对".into())
}

pub(crate) fn record_not_found() -> Error {
    Error::NotFound("健康检查运行记录不存在".into())
}

pub(crate) fn save_membership_page_catalog_mismatch() -> Error {
    Error::ConflictError("目录池成员与目录页面进度不一致".into())
}

pub(crate) fn selection_missing() -> Error {
    Error::ConflictError("已选品供给缺少可供事实".into())
}

pub(crate) fn source_product_invalid() -> Error {
    Error::ValidationError("来源商品数量超限".into())
}

pub(crate) fn source_quantity_unavailable() -> Error {
    Error::ValidationError("来源可供数量无法解析".into())
}

pub(crate) fn specification_source_disallowed() -> Error {
    Error::ConflictError("订货规格的来源商品分组待核实，不能按缺项撤回".into())
}

pub(crate) fn start_background_job_task_not_found() -> Error {
    Error::NotFound("后台任务不存在".into())
}

pub(crate) fn supplier_connection_changed() -> Error {
    Error::ConflictError("同步期间供应商连接设置已变化，请刷新设置后重新同步商品".into())
}

pub(crate) fn task_conflict() -> Error {
    Error::ConflictError("同步任务已停止".into())
}

pub(crate) fn task_not_found() -> Error {
    Error::NotFound("健康检查任务不存在".into())
}

pub(crate) fn task_start_end_already_ended() -> Error {
    Error::ConflictError("后台任务已开始或已结束".into())
}

pub(crate) fn task_supplier_blocked() -> Error {
    Error::BusinessLogicError("此任务不是供应商连接检查或商品同步任务，请从对应连接重新选择任务".into())
}

pub(crate) fn withdraw_record_missing() -> Error {
    Error::ValidationError("撤回记录缺少商品身份".into())
}

pub(crate) const CATALOG_MEMBERSHIP_INCOMPLETE: &str =
    "供应商尚未确认完整商品范围，暂不下架未查到的商品，请核对供应商目录";

pub(crate) const CATALOG_MEMBERSHIP_RESUMABLE_FAILURE: &str =
    "商品范围核对已暂停，系统将从已保存的位置继续，请稍后查看进度";

pub(crate) const CATALOG_SYNC_NOT_ENABLED: &str = "当前供应商尚未开通商品同步，请联系管理员核对连接功能";

pub(crate) const CATALOG_SYNC_RESUMABLE_FAILURE: &str =
    "商品同步已暂停，系统将从已处理的位置继续，请稍后查看进度";

pub(crate) const CATALOG_SYNC_SAVE_FAILED: &str =
    "商品同步保存失败，已保存的商品保留；请继续同步或联系管理员";

pub(crate) const CATALOG_SYNC_STATE_CHANGED: &str =
    "同步任务、供应商商品或连接设置已变化，请刷新后重新同步商品";

pub(crate) const CONNECTION_CHANGED_DURING_HEALTH_CHECK: &str =
    "检查期间连接设置已变化，请按当前设置重新检查后再启用连接";

pub(crate) const HEALTH_CHECK_INTERRUPTED: &str = "原健康检查执行中断，结果无法确认，请重新发起检查";

pub(crate) const HEALTH_CHECK_TIMEOUT: &str = "健康检查等待供应商响应超时，请重新发起检查";

pub(crate) const HEALTH_CHECK_AUTHORIZATION_REVOKED: &str =
    "发起人已无健康检查权限，请由有权限的账号重新发起";
