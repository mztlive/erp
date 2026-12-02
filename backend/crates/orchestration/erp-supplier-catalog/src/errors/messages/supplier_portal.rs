use crate::Error;

pub(crate) fn active_supplier_supplier_forbidden() -> Error {
    Error::Forbidden("供应商已停用".into())
}

pub(crate) fn attachment_not_found() -> Error {
    Error::NotFound("附件未关联当前提报单".into())
}

pub(crate) fn attachment_not_found_or_inaccessible() -> Error {
    Error::NotFound("附件不存在或无权访问".into())
}

pub(crate) fn attachment_status_owner_mismatch() -> Error {
    Error::Forbidden("附件归属、保留状态或完整性无效".into())
}

pub(crate) fn command_receipt_corrupt() -> Error {
    Error::Internal("门户命令终态回执类型损坏".into())
}

pub(crate) fn configuration_assignee_forbidden() -> Error {
    Error::Forbidden("请先配置当前启用且具确认资格的内部处理人".into())
}

pub(crate) fn count_invalid() -> Error {
    Error::ValidationError("每批最多100条SKU或供给行".into())
}

pub(crate) fn create_invalid() -> Error {
    Error::ValidationError("请先创建提报单，再上传关联素材".into())
}

pub(crate) fn current_matches_actor_actor_unauthenticated() -> Error {
    Error::Unauthenticated("内部账号已失效".into())
}

pub(crate) fn data_content_type_application_invalid() -> Error {
    Error::ValidationError("门户资料须为 5 MiB 内的有效静态 PDF".into())
}

pub(crate) fn deserialize_invalid() -> Error {
    Error::ValidationError("这行申请资料不完整或填写有误，请按表格列核对后重新提交".into())
}

pub(crate) fn draft_revision_required() -> Error {
    Error::ValidationError("修改草稿必须提供版本".into())
}

pub(crate) fn existing_service_ordering_identity_conflict() -> Error {
    Error::ConflictError("已存在供给，请明确核对其版本并转条款修订".into())
}

pub(crate) fn id_not_found() -> Error {
    Error::NotFound("合作申请不存在".into())
}

pub(crate) const ID_TARGET_OFFERING_NOT_FOUND: &str = "申请供给不存在";
pub(crate) fn image_invalid() -> Error {
    Error::ValidationError("门户图片格式、大小或真实尺寸无效".into())
}

pub(crate) fn image_not_found_or_inaccessible() -> Error {
    Error::NotFound("图片不存在或无权访问".into())
}

pub(crate) fn image_source_not_found() -> Error {
    Error::NotFound("图片来源不存在".into())
}

pub(crate) fn image_source_not_found_or_inaccessible() -> Error {
    Error::NotFound("图片来源不存在或无权访问".into())
}

pub(crate) fn internal_actor_unauthenticated() -> Error {
    Error::Unauthenticated("内部账号不存在".into())
}

pub(crate) fn line_no_required() -> Error {
    Error::ValidationError("行号及操作号必须非空且不可重复".into())
}

pub(crate) fn maintenance_required() -> Error {
    Error::ValidationError("首次供给必须明确内部维护人".into())
}

pub(crate) fn new_product_subject_submission_not_submitted() -> Error {
    Error::ConflictError("新品尚未提交".into())
}

pub(crate) fn new_product_supply_snapshot_terms_invalid() -> Error {
    Error::ValidationError("供货条款填写不完整或格式有误，请核对价格、税率和起订量".into())
}

pub(crate) fn new_product_withdraw_submission_not_submitted() -> Error {
    Error::ConflictError("申请尚未提交".into())
}

pub(crate) fn now_u64_failed() -> Error {
    Error::Internal("当前时钟无效".into())
}

pub(crate) const OBJECT_SUPPLIER_FORBIDDEN: &str = "供应商已停用";
pub(crate) const OBJECT_SUPPLIER_NOT_FOUND: &str = "申请供应商不存在";
pub(crate) fn parse_invalid() -> Error {
    Error::ValidationError("申请内容不符合要求，请核对表单中填写的资料后重新提交".into())
}

pub(crate) fn parse_row_invalid() -> Error {
    Error::ValidationError("可供行缺少供给标识".into())
}

pub(crate) fn parse_row_submission_required() -> Error {
    Error::ValidationError("新品批量必须明确准备或最终提交阶段".into())
}

pub(crate) fn pdf_image_unsupported() -> Error {
    Error::ValidationError("门户素材仅支持 JPEG、PNG、WebP 图片及静态 PDF 资料".into())
}

pub(crate) const PERMISSION_MISMATCH: &str = "当前操作权限与申请类型不匹配，请刷新页面后重试";
pub(crate) fn prepare_new_product_review_submission_missing() -> Error {
    Error::Internal("缺少冻结提交".into())
}

pub(crate) fn product_maintenance_required() -> Error {
    Error::ValidationError("必须明确商品及供给内部维护人".into())
}

pub(crate) const READ_TRANSACTION_REQUIRED: &str = "内部门户读取必须使用快照事务";
pub(crate) fn read_unreadable() -> Error {
    Error::ValidationError("这行申请资料无法读取，请按表格列重新填写".into())
}

pub(crate) fn reason_required() -> Error {
    Error::ValidationError("退回必须填写原因".into())
}

pub(crate) fn receipt_corrupt() -> Error {
    Error::Internal("门户拒绝回执内容损坏".into())
}

pub(crate) fn receipt_missing() -> Error {
    Error::Internal("门户拒绝回执缺失".into())
}

pub(crate) fn receipt_reason_missing() -> Error {
    Error::Internal("门户拒绝回执原因缺失".into())
}

pub(crate) const RELATION_SOURCE_INVALID: &str = "门户材料未登记该来源关系";
pub(crate) fn request_readable_db_authorization_not_found() -> Error {
    Error::NotFound("申请不存在或无权查看".into())
}

pub(crate) fn review_cooperation_supplier_not_found() -> Error {
    Error::ConflictError("供应商商务档案不存在".into())
}

pub(crate) fn review_new_product_invalid() -> Error {
    Error::ValidationError("新品审核必须填写真实核对或匹配理由".into())
}

pub(crate) fn revision_required() -> Error {
    Error::ValidationError("修改申请必须提供版本".into())
}

pub(crate) fn sku_data_required() -> Error {
    Error::ValidationError("每批必须包含1至100条SKU或供给数据".into())
}

pub(crate) fn sku_missing() -> Error {
    Error::Internal("正式SKU缺少原始提报行".into())
}

pub(crate) fn sku_pdf_disallowed() -> Error {
    Error::ValidationError("PDF 资料不得用作商品或 SKU 图片".into())
}

pub(crate) fn sku_product_disallowed() -> Error {
    Error::BusinessLogicError("停用商品或SKU不能开放报价".into())
}

pub(crate) fn sku_unit_blocked() -> Error {
    Error::BusinessLogicError("SKU基础单位已停用".into())
}

pub(crate) fn sku_unit_invalid() -> Error {
    Error::ValidationError("请完成品牌分类单位及SKU映射".into())
}

pub(crate) fn sku_unit_not_found() -> Error {
    Error::BusinessLogicError("SKU基础单位不存在".into())
}

pub(crate) const SOURCE_INVALID: &str = "此材料分区没有既有供给来源";
pub(crate) const SOURCE_RESOURCE_REQUIRED: &str = "门户材料来源必须使用对应资源的完整对象模型";
pub(crate) fn submission_draft_required() -> Error {
    Error::ValidationError("新品批量提交必须指定原草稿标识".into())
}

pub(crate) fn submission_missing() -> Error {
    Error::Internal("新品缺少冻结提交".into())
}

pub(crate) fn submission_not_submitted() -> Error {
    Error::ConflictError("合作申请尚未提交".into())
}

pub(crate) fn submission_required() -> Error {
    Error::ValidationError("仅新品批量必须明确准备或最终提交阶段".into())
}

pub(crate) fn submission_supplier_forbidden() -> Error {
    Error::Forbidden("原始提交人供应商绑定已失效".into())
}

pub(crate) fn supplier_disallowed() -> Error {
    Error::Forbidden("供应商身份不能操作内部审核".into())
}

pub(crate) const SUPPLIER_FORBIDDEN: &str = "供应商已停用";
pub(crate) fn supplier_missing() -> Error {
    Error::ConflictError("供应商缺少当前商务档案".into())
}

pub(crate) const SUPPLIER_NOT_FOUND: &str = "供应商不存在";
pub(crate) const SUPPLIER_NOT_FOUND_OR_INACCESSIBLE: &str = "供应商不存在或无权查看";
pub(crate) fn supplier_permission_missing() -> Error {
    Error::Forbidden("当前账号缺少供应商门户管理或确认权限".into())
}

pub(crate) const SUPPLIER_SOURCE_OWNER_MISMATCH: &str = "门户材料归属必须沿真实供应商或供给来源检查";
pub(crate) fn supplier_task_not_found() -> Error {
    Error::NotFound("供应商申请任务不存在".into())
}

pub(crate) fn supplier_time_invalid() -> Error {
    Error::ValidationError("请人工核对供应商实际填报时间后确认首次报价".into())
}

pub(crate) fn task_changed() -> Error {
    Error::ConflictError("确认任务已变化".into())
}

pub(crate) fn task_supplier_mismatch() -> Error {
    Error::ConflictError("任务与供应商申请不一致".into())
}

pub(crate) const TERMS_INVALID: &str = "供货条款填写不完整或格式有误，请核对价格、税率和起订量";
pub(crate) fn valid_invalid() -> Error {
    Error::ValidationError("批量模式与申请类型不符".into())
}

pub(crate) fn validate_reported_times_supplier_time_invalid() -> Error {
    Error::ValidationError("请人工核对每行供应商实际填报时间后确认".into())
}

pub(crate) fn validate_snapshot_units_not_found() -> Error {
    Error::NotFound("供给不存在".into())
}
