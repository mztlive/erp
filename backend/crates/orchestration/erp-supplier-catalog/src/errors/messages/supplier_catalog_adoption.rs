use crate::Error;

pub(crate) fn abort_unpublished_operation_record_missing() -> Error {
    Error::Internal("原确认记录缺失".into())
}

pub(crate) fn api_product_invalid() -> Error {
    Error::ValidationError("API 商品选品不创建卡券类目".into())
}

pub(crate) fn automatic_row_with_anchor_selection_invalid() -> Error {
    Error::ValidationError("选品已改为自动匹配，请刷新页面后重新预览".into())
}

pub(crate) fn batch_actor_forbidden() -> Error {
    Error::Forbidden("入库确认账号已失效，请恢复授权后查询原操作".into())
}

pub(crate) fn batch_data_scope_not_found() -> Error {
    Error::NotFound("入库批次不存在或不在当前数据范围".into())
}

pub(crate) fn batch_draft_operation_as_deref_conflict() -> Error {
    Error::ConflictError("原入库确认已中断，请重新核对".into())
}

pub(crate) fn batch_execution_actor_forbidden() -> Error {
    Error::Forbidden("入库确认人缺失，请人工核查原操作".into())
}

pub(crate) fn batch_matching_failed() -> Error {
    Error::Internal("原入库资料缺失，请人工核查".into())
}

pub(crate) fn batch_not_found() -> Error {
    Error::NotFound("入库批次不存在".into())
}

pub(crate) fn batch_revision_invalid() -> Error {
    Error::ValidationError("批次版本超限".into())
}

pub(crate) fn batch_supplier_changed() -> Error {
    Error::Forbidden("原批次所属供应商已变更，请取消后重新选择".into())
}

pub(crate) fn batch_task_conflict() -> Error {
    Error::ConflictError("本批次没有准备任务".into())
}

pub(crate) fn code_unavailable() -> Error {
    Error::Internal("入库确认无法编码".into())
}

pub(crate) fn confirm_batch_row_failed() -> Error {
    Error::Internal("原入库操作缺失，请人工核查".into())
}

pub(crate) fn confirmation_preview_selection_not_found() -> Error {
    Error::NotFound("选品预览不存在".into())
}

pub(crate) fn create_conflict() -> Error {
    Error::ConflictError("品牌创建冲突，请检查品牌是否停用后重试".into())
}

pub(crate) fn create_resolution_invalid() -> Error {
    Error::ValidationError("没有匹配的 SKU，请选择适用于当前商品类型的启用公司分类".into())
}

pub(crate) fn created_in_batch_product_invalid() -> Error {
    Error::ValidationError("商品类型无效".into())
}

pub(crate) fn draft_save_incomplete() -> Error {
    Error::ConflictError("草稿保存尚未完成".into())
}

pub(crate) fn draft_task_missing() -> Error {
    Error::Internal("草稿任务缺失".into())
}

pub(crate) fn draft_write_conflict() -> Error {
    Error::ConflictError("已有部分草稿写入，请先重试完成本次保存".into())
}

pub(crate) fn ensure_bound_product_product_missing() -> Error {
    Error::ConflictError("已关联公司商品缺少当前资料".into())
}

pub(crate) fn excluded_ids_iter_collect_invalid() -> Error {
    Error::ValidationError("排除项不能重复".into())
}

pub(crate) fn existing_base_is_deleted_conflict() -> Error {
    Error::ConflictError("原操作号已用于其他确认，请核对原请求".into())
}

pub(crate) fn fingerprint_selection_invalid() -> Error {
    Error::ValidationError("选择操作号无效".into())
}

pub(crate) fn freeze_batch_header_conflict() -> Error {
    Error::ConflictError("同一操作号已用于不同入库确认".into())
}

pub(crate) fn group_anchor_target_conflict() -> Error {
    Error::ConflictError("同源依据未匹配到现有公司 SKU，请重新核对".into())
}

pub(crate) fn group_anchor_target_product_not_found() -> Error {
    Error::ConflictError("同源依据的公司商品资料已不存在".into())
}

pub(crate) fn handle_missing() -> Error {
    Error::Internal("处理标记缺失".into())
}

pub(crate) fn handle_request_missing() -> Error {
    Error::Internal("原处理请求缺失".into())
}

pub(crate) fn handle_task_changed() -> Error {
    Error::ConflictError("处理任务已变化，请重新读取".into())
}

pub(crate) fn handle_task_missing() -> Error {
    Error::Internal("处理任务缺失".into())
}

pub(crate) fn has_inflight_batch_items_process_db_conflict() -> Error {
    Error::ConflictError("入库正在执行，请先查看结果".into())
}

pub(crate) fn materialize_target_source_product_owner_mismatch() -> Error {
    Error::ConflictError("来源商品的公司归属已变化，请重新核对".into())
}

pub(crate) fn parse_failed() -> Error {
    Error::Internal("自动匹配尚未解析".into())
}

pub(crate) fn prepare_batch_operation_failed() -> Error {
    Error::Internal("原确认行缺失".into())
}

pub(crate) fn prepare_chunk_failed() -> Error {
    Error::Internal("冻结的成员分块缺失，请联系管理员".into())
}

pub(crate) fn product_conflict() -> Error {
    Error::ConflictError("本批商品尚未核对完成".into())
}

pub(crate) fn product_delete_invalid() -> Error {
    Error::ValidationError("部分已选商品已删除或不可访问，请恢复来源后重试，或取消本批重新选择".into())
}

pub(crate) fn product_invalid() -> Error {
    Error::ValidationError("商品业务类型无效".into())
}

pub(crate) fn product_missing() -> Error {
    Error::ConflictError("公司商品缺少当前资料".into())
}

pub(crate) const PRODUCT_NAME_REQUIRED: &str = "公司商品名称不能为空";
pub(crate) fn product_not_found() -> Error {
    Error::ConflictError("同源依据的公司商品已不存在".into())
}

pub(crate) fn product_request_selection_product_invalid() -> Error {
    Error::ValidationError("请选择新建商品".into())
}

pub(crate) fn product_result_changed() -> Error {
    Error::ConflictError("商品匹配结果已变化，请刷新自动匹配结果后重新确认".into())
}

pub(crate) fn product_selection_invalid() -> Error {
    Error::ValidationError("商品不属于本次选品范围".into())
}

pub(crate) fn product_specification_changed() -> Error {
    Error::ConflictError("公司商品规格、单位或版本已变化".into())
}

pub(crate) fn product_specification_not_found() -> Error {
    Error::NotFound("公司商品规格不存在".into())
}

pub(crate) fn product_unit_unavailable() -> Error {
    Error::ValidationError("无法确定商品单位".into())
}

pub(crate) fn product_unsupported() -> Error {
    Error::ValidationError("公司分类已停用或不支持该商品类型".into())
}

pub(crate) fn query_batch_submission_scope_invalid() -> Error {
    Error::ValidationError("原确认项不属于本批范围".into())
}

pub(crate) fn query_scope_mismatch() -> Error {
    Error::ConflictError("原入库确认与查询范围不一致".into())
}

pub(crate) fn record_conflict() -> Error {
    Error::ConflictError("原入库确认记录不完整，请继续核查".into())
}

pub(crate) fn record_missing() -> Error {
    Error::Internal("原入库确认记录缺失".into())
}

pub(crate) fn request_idempotency_key_trim_invalid() -> Error {
    Error::ValidationError("请提供有效入库操作号".into())
}

pub(crate) fn request_items_iter_invalid() -> Error {
    Error::ValidationError("单项调整身份不能为空或重复".into())
}

pub(crate) fn resolve_in_snapshot_selection_expired() -> Error {
    Error::ConflictError("选品预览已过期，请重新预览".into())
}

pub(crate) fn resolve_unit_mapping_product_unit_unavailable() -> Error {
    Error::ValidationError("无法确定商品单位，请选择公司计量单位".into())
}

pub(crate) fn resolve_unit_mapping_selection_unit_invalid() -> Error {
    Error::ValidationError("请选择启用的公司计量单位".into())
}

pub(crate) fn result_code_unavailable() -> Error {
    Error::Internal("匹配结果无法编码".into())
}

pub(crate) fn result_disallowed() -> Error {
    Error::ConflictError("该项已完成或结果待核实，不能修改原操作".into())
}

pub(crate) fn reuse_target_failed() -> Error {
    Error::Internal("复用目标缺失".into())
}

pub(crate) fn revision_conflict() -> Error {
    Error::ConflictError("原版本已用于其他修改，请重新读取批次".into())
}

pub(crate) fn rows_iter_any_conflict() -> Error {
    Error::ConflictError("本批正在执行，请完成后处理剩余项".into())
}

pub(crate) fn same_brand_conflict() -> Error {
    Error::ConflictError("公司品牌不存在".into())
}

pub(crate) fn save_task_mismatch() -> Error {
    Error::Internal("保存任务类型不一致".into())
}

pub(crate) fn scope_invalid() -> Error {
    Error::ValidationError("原入库确认身份或范围无效".into())
}

pub(crate) fn selected_items_product_invalid() -> Error {
    Error::ValidationError("当前筛选没有可选商品".into())
}

pub(crate) fn selection_batch_unavailable() -> Error {
    Error::Internal("选品批次无法编码".into())
}

pub(crate) fn selection_code_unavailable() -> Error {
    Error::Internal("选品资料无法编码".into())
}

pub(crate) fn selection_expired() -> Error {
    Error::ConflictError("选品预览已过期，未完成行须重新预览".into())
}

pub(crate) fn selection_invalid() -> Error {
    Error::ValidationError("本次选品资料过多，请缩小范围后分批预览".into())
}

pub(crate) fn selection_missing() -> Error {
    Error::ValidationError("缺少选品筛选条件".into())
}

pub(crate) fn selection_not_found() -> Error {
    Error::ValidationError("选品冻结行不存在".into())
}

pub(crate) fn selection_product_invalid() -> Error {
    Error::ValidationError("请选择新建公司商品".into())
}

pub(crate) fn selection_scope_conflict() -> Error {
    Error::ConflictError("原选择操作号已用于其他范围，请重新选择".into())
}

pub(crate) fn selection_scope_invalid() -> Error {
    Error::ValidationError("选择范围过大".into())
}

pub(crate) fn selection_source_duplicate() -> Error {
    Error::ValidationError("请选择不重复的来源规格或使用全部筛选结果".into())
}

pub(crate) fn selection_source_empty() -> Error {
    Error::ValidationError("当前选择为空、来源不可访问或排除项不属于本次范围".into())
}

pub(crate) fn selection_specification_failed() -> Error {
    Error::Internal("选品新建规格结果不完整".into())
}

pub(crate) fn selection_specification_invalid() -> Error {
    Error::ValidationError("请选择新建规格".into())
}

pub(crate) fn selection_submission_conflict() -> Error {
    Error::ConflictError("同一操作号已用于不同选品提交".into())
}

pub(crate) fn selection_unit_invalid() -> Error {
    Error::ValidationError("请选择单位并填写来源规格映射".into())
}

pub(crate) fn sku_binding_not_found() -> Error {
    Error::ConflictError("已绑定或已占用条码的公司 SKU 不存在，请先核对商品档案".into())
}

pub(crate) fn sku_missing() -> Error {
    Error::ConflictError("公司 SKU 缺少当前资料".into())
}

pub(crate) fn sku_product_missing() -> Error {
    Error::Internal("已有 SKU 缺少商品身份".into())
}

pub(crate) fn sku_source_owner_mismatch() -> Error {
    Error::ConflictError("匹配 SKU 与既有来源商品归属不一致，请先核对商品档案".into())
}

pub(crate) fn source_binding_mismatch() -> Error {
    Error::ConflictError("来源绑定的公司商品已停用或类型、品牌不一致".into())
}

pub(crate) fn source_binding_not_found() -> Error {
    Error::ConflictError("来源绑定的公司商品不存在".into())
}

pub(crate) fn source_field_exceeded() -> Error {
    Error::ValidationError("来源介绍超过公司字段512字限制，请整理公司介绍或明确清空；完整来源资料保留".into())
}

pub(crate) const SOURCE_NAME_EXCEEDED: &str = "来源名称超过公司字段128字限制，请填写公司展示名称";
pub(crate) fn source_product_changed() -> Error {
    Error::ConflictError("来源商品关联已变化，请重新确认".into())
}

pub(crate) fn source_product_conflict() -> Error {
    Error::ConflictError("同一来源商品已关联其他公司商品，请核对来源规格".into())
}

pub(crate) fn source_product_mismatch() -> Error {
    Error::ConflictError("同一来源商品的分类、品牌或业务类型映射不一致".into())
}

pub(crate) fn source_product_owner_mismatch() -> Error {
    Error::ConflictError("同一来源商品的公司商品归属已变化，请重新核对".into())
}

pub(crate) fn source_product_owner_mismatch_changed() -> Error {
    Error::ConflictError("来源商品归属已变化，请核对供应商连接".into())
}

pub(crate) fn source_scope_invalid() -> Error {
    Error::ValidationError("调整项不属于本批来源范围".into())
}

pub(crate) fn source_specification_disallowed() -> Error {
    Error::ValidationError("同一来源规格不能重复调整".into())
}

pub(crate) fn source_specification_missing() -> Error {
    Error::ValidationError("来源规格缺失、发生变化或商品类型不支持，请先核对来源商品".into())
}

pub(crate) fn source_specification_required() -> Error {
    Error::ValidationError("重新核对项必须为本批可编辑且不重复的来源规格".into())
}

pub(crate) fn source_supplier_changed() -> Error {
    Error::ConflictError("来源资料或供应商采购报价已变化，请查看新旧信息后重新核对".into())
}

pub(crate) fn source_unit_mismatch() -> Error {
    Error::ValidationError("来源单位与公司单位不一致，不支持自动换算，请核对单位字典".into())
}

pub(crate) fn specification_exceeded() -> Error {
    Error::ValidationError("当前筛选超过 500 个规格，请缩小筛选范围后分批选品".into())
}

pub(crate) fn specification_missing() -> Error {
    Error::ConflictError("公司规格缺少当前价格资料".into())
}

pub(crate) fn specification_not_found() -> Error {
    Error::ConflictError("公司规格已不存在，请重新核对".into())
}

pub(crate) fn specification_result_missing() -> Error {
    Error::Internal("新规格准备结果缺失".into())
}

pub(crate) fn status_missing() -> Error {
    Error::Internal("准备状态缺失".into())
}

pub(crate) fn step_invalid() -> Error {
    Error::ValidationError("入库步骤无效".into())
}

pub(crate) fn submission_batch_already_submitted() -> Error {
    Error::ConflictError("已提交批次不能修改选择范围".into())
}

pub(crate) fn submission_fingerprint_conflict() -> Error {
    Error::ConflictError("确认项尚未完成核对".into())
}

pub(crate) fn submission_missing() -> Error {
    Error::Internal("原入库资料缺失，禁止重复提交".into())
}

pub(crate) fn submission_preflight_scope_invalid() -> Error {
    Error::ValidationError("确认项不属于本批冻结范围".into())
}

pub(crate) fn supplier_configuration_not_configured() -> Error {
    Error::BusinessLogicError("当前供应商尚未配置商品同步，请联系管理员完成连接设置".into())
}

pub(crate) fn supplier_product_unsupported() -> Error {
    Error::BusinessLogicError("当前供应商不支持自动同步商品，请联系管理员核对可用的导入方式".into())
}

pub(crate) fn supplier_withdraw_already_withdrawn() -> Error {
    Error::BusinessLogicError("供应商已撤回该规格，不能选品".into())
}

pub(crate) fn task_missing() -> Error {
    Error::Internal("核对任务缺失".into())
}

pub(crate) fn task_not_found() -> Error {
    Error::NotFound("无待执行入库任务".into())
}

pub(crate) fn task_restricted() -> Error {
    Error::ConflictError("只能操作已中断的任务".into())
}

pub(crate) fn tax_rate_invalid() -> Error {
    Error::ValidationError("请补齐进项税率与供给有效期".into())
}

pub(crate) fn template_not_found() -> Error {
    Error::ValidationError("配送模板不存在，请重新选择".into())
}

pub(crate) fn template_supplier_invalid() -> Error {
    Error::ValidationError("配送模板不属于当前供应商".into())
}

pub(crate) fn unaccepted_fingerprint_code_unavailable() -> Error {
    Error::Internal("原入库确认无法编码".into())
}

pub(crate) fn unique_len_excluded_invalid() -> Error {
    Error::ValidationError("排除项必须属于本批且不能重复".into())
}

pub(crate) fn unit_not_found() -> Error {
    Error::ValidationError("公司品牌或基础单位不存在或已停用".into())
}

pub(crate) fn unit_parse_failed() -> Error {
    Error::Internal("计量单位尚未解析".into())
}

pub(crate) const IMPORT_RESULT_RECOVERY_IN_PROGRESS: &str = "执行中断，正在查询原入库结果";
pub(crate) const IMPORT_RESULT_AWAITS_CONFIRMATION: &str =
    "操作结果暂无法确认，正在查询原入库结果，请勿重复提交";
pub(crate) const BATCH_PREPARATION_INTERRUPTED: &str =
    "准备中断，已完成部分已保存，请重试；持续失败请联系管理员";
