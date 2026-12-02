use crate::Error;

pub(crate) fn amount_scope_out_of_range() -> Error {
    Error::ValidationError("批量售价计算超出金额范围".into())
}

pub(crate) fn batch_changed() -> Error {
    Error::ConflictError("入库批次已变化，请刷新后重新核对".into())
}

pub(crate) fn batch_draft_changed() -> Error {
    Error::ConflictError("批次草稿操作已变化，请重新读取后重试".into())
}

pub(crate) fn batch_handle_changed() -> Error {
    Error::ConflictError("批次处理进度已变化，请重新读取".into())
}

pub(crate) fn batch_save_conflict() -> Error {
    Error::ConflictError("批次正在保存或核对，请稍后重试".into())
}

pub(crate) fn batch_source_duplicate() -> Error {
    Error::ValidationError("批次来源规格重复，请重新建立选择范围".into())
}

pub(crate) fn bulk_value_minimum_quantity_invalid() -> Error {
    Error::ValidationError("公司集采参考价与公司集采起订量须同时填写或同时留空".into())
}

pub(crate) fn catalog_adoption_supplier_procurement_disallowed() -> Error {
    Error::ValidationError("供应商采购报价不能为负数，请核实报价后再继续".into())
}

pub(crate) fn draft_save_disallowed() -> Error {
    Error::ConflictError("草稿尚未保存完成，不能开始核对".into())
}

pub(crate) fn dropship_value_bulk_invalid() -> Error {
    Error::ValidationError("公司销售参考价及市场参考价不能为负数".into())
}

pub(crate) fn edit_mapping_result_disallowed() -> Error {
    Error::ConflictError("该项已确认执行或结果待核实，不能调整资料".into())
}

pub(crate) fn edit_terms_result_disallowed() -> Error {
    Error::ConflictError("该项已确认执行或结果待核实，不能调整供给".into())
}

pub(crate) fn editable_conflict() -> Error {
    Error::ConflictError("该项已确认执行，不能应用资料补值".into())
}

pub(crate) fn field_disallowed() -> Error {
    Error::ValidationError("不允许批量清空该字段".into())
}

pub(crate) fn field_disallowed_duplicate() -> Error {
    Error::ValidationError("同一字段不能重复清空或同时补值".into())
}

pub(crate) fn handle_conflict() -> Error {
    Error::ConflictError("本次处理已完成".into())
}

pub(crate) fn mark_unknown_requires_eligible_state() -> Error {
    Error::ConflictError("只有执行中的原操作可以登记为待核实".into())
}

pub(crate) fn minimum_quantity_value_is_some_and_invalid() -> Error {
    Error::ValidationError("公司集采起订量须大于零，最多六位小数".into())
}

pub(crate) fn policy_allows_bulk_invalid() -> Error {
    Error::ValidationError("公司代发价为空，不能使用集采与代发同价，请先填写代发价".into())
}

pub(crate) fn product_result_changed() -> Error {
    Error::ConflictError("公司商品匹配结果已变化，请重新初始化新规格售价后核对".into())
}

pub(crate) fn product_selection_required() -> Error {
    Error::ValidationError("勾选商品与当前筛选必须选择且只能选择一种".into())
}

pub(crate) fn quantity_invalid() -> Error {
    Error::ValidationError("准备分块数量超限".into())
}

pub(crate) fn quote_supplier_procurement_disallowed() -> Error {
    Error::ValidationError("供应商采购报价不能为负数，请核实报价".into())
}

pub(crate) fn ratio_amount_disallowed() -> Error {
    Error::ValidationError("加价比例和售价金额不能为负数".into())
}

pub(crate) fn result_disallowed() -> Error {
    Error::ConflictError("该项已确认执行或结果待核实，不能修改原操作".into())
}

pub(crate) fn result_retry_disallowed() -> Error {
    Error::ConflictError("当前结果不能作为明确失败重试".into())
}

pub(crate) fn result_source_mismatch() -> Error {
    Error::ConflictError("入库结果与原操作来源不一致".into())
}

pub(crate) fn selection_changed() -> Error {
    Error::ConflictError("选品预览已变化或过期，请重新预览".into())
}

pub(crate) fn selection_command_unavailable() -> Error {
    Error::Internal("选品命令无法编码".into())
}

pub(crate) fn selection_complete_draft_operation_work_conflict() -> Error {
    Error::ConflictError("预览已失效，请重新核对后确认入库".into())
}

pub(crate) fn selection_mismatch() -> Error {
    Error::ConflictError("准备进度与本次选择不一致".into())
}

pub(crate) fn selection_not_found_or_inaccessible() -> Error {
    Error::NotFound("选品预览不存在或无权使用".into())
}

pub(crate) fn selection_product_duplicate() -> Error {
    Error::ValidationError("请选择 1 至 500 个不重复的商品规格".into())
}

pub(crate) fn selection_receipt_invalid() -> Error {
    Error::Internal("选品回执无效，禁止重复创建".into())
}

pub(crate) fn selection_scope_invalid() -> Error {
    Error::ValidationError("确认行不属于本次冻结的选品范围".into())
}

pub(crate) fn sku_duplicate() -> Error {
    Error::ValidationError("已存在公司 SKU 保留原价，不能在本批修改".into())
}

pub(crate) fn sku_specification_changed() -> Error {
    Error::ConflictError("同源规格关联的公司商品或 SKU 已变化，请重新核对".into())
}

pub(crate) fn source_mapping_required() -> Error {
    Error::ValidationError("来源分类映射不能为空或重复".into())
}

pub(crate) fn source_specification_disallowed() -> Error {
    Error::ConflictError("该来源规格已完成选品，不能通过重复选品更换关联或条款".into())
}

pub(crate) fn source_specification_invalid() -> Error {
    Error::ValidationError("来源规格不属于本次冻结范围".into())
}

pub(crate) fn specification_duplicate() -> Error {
    Error::ValidationError("请确认至少一个不重复的可入库规格".into())
}

pub(crate) fn specification_product_mismatch() -> Error {
    Error::ConflictError("同源规格关联的公司商品不一致，请重新核对".into())
}

pub(crate) fn specification_revision_duplicate() -> Error {
    Error::ValidationError("每次确认须为 1 至 50 个不重复规格，并提供有效版本和操作号".into())
}

pub(crate) fn status_disallowed() -> Error {
    Error::ConflictError("当前准备状态不允许此操作".into())
}

pub(crate) fn status_operation_id_frozen_row_conflict() -> Error {
    Error::ConflictError("该项未确认或已被领取，不能重复执行".into())
}

pub(crate) fn status_preview_version_frozen_row_conflict() -> Error {
    Error::ConflictError("该项尚未完成当前核对或已确认执行".into())
}

pub(crate) fn supplier_image_conflict() -> Error {
    Error::ConflictError("供应商图片内容在预览后发生变化，请重新同步并预览后确认".into())
}

pub(crate) fn supplier_procurement_disallowed() -> Error {
    Error::ValidationError("供应商尚未提供采购报价，暂不能计算售价，请补齐报价后再试".into())
}

pub(crate) fn supplier_procurement_invalid() -> Error {
    Error::ValidationError("供应商尚未提供采购报价，请等待报价补齐后重新核对".into())
}

pub(crate) fn supplier_product_changed() -> Error {
    Error::ConflictError("供应商商品或选品状态已变化，请重新预览".into())
}

pub(crate) fn task_status_disallowed() -> Error {
    Error::ConflictError("准备任务已停止，不能覆盖当前状态".into())
}

pub(crate) const BULK_DRAFT_UPDATE_UNSAFE: &str = "当前无法安全更新批量草稿，请刷新后重试";
pub(crate) const BULK_DRAFT_PAGE_LIMIT: &str = "批量草稿页长必须为1至200";
