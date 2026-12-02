use crate::Error;

pub(crate) fn base_is_deleted_not_found() -> Error {
    Error::NotFound("找不到该新品提报单，请刷新列表后重试".into())
}

pub(crate) fn category_confirmation_blocked() -> Error {
    Error::BusinessLogicError("分类尚未完成有效匹配".into())
}

pub(crate) fn category_confirmation_failed() -> Error {
    Error::Internal("分类核对理由缺失".into())
}

pub(crate) fn category_confirmation_mapping_missing() -> Error {
    Error::Internal("新品生效映射缺失".into())
}

pub(crate) const CATEGORY_HIERARCHY_PRODUCT_BLOCKED: &str = "商品分类上级已停用";
pub(crate) const COMMAND_DRAFT_ID_BASE_VALIDATION: &str = "建档决定与新品提报身份不一致";
pub(crate) const CONVERSION_RESULT_REQUIRED: &str = "包装关系及转换结果必须由供应商明确确认后重新提交";
pub(crate) fn current_submission_id_submission_missing() -> Error {
    Error::BusinessLogicError("申请缺少当前提交".into())
}

pub(crate) fn draft_supplier_id_not_found() -> Error {
    Error::NotFound("新品申请不存在".into())
}

pub(crate) const DUPLICATE_SKU_CANDIDATE_PRODUCT_SPECIFICATION_CONFLICT: &str =
    "所选商品规格资料不完整，请核对商品档案后再匹配";
pub(crate) const ENSURE_CATEGORY_HIERARCHY_MAPPING_VALIDATION: &str = "分类映射须冻结完整根到叶路径";
pub(crate) fn ensure_dictionaries_blocked() -> Error {
    Error::BusinessLogicError("品牌尚未完成有效匹配".into())
}

pub(crate) const ENSURE_SKU_RESULT_SKU_REQUIRED: &str = "本次新建 SKU 必须保持未上架";
pub(crate) fn expected_actual_conflict() -> Error {
    Error::ConflictError("分类完整路径已变化，请重新核对每级分类".into())
}

pub(crate) fn expected_base_version_conflict() -> Error {
    Error::ConflictError("新品提报已变化，请刷新后重新核对".into())
}

pub(crate) fn handle_duplicate() -> Error {
    Error::ConflictError("该新品提报已处理，无需重复确认，请刷新查看最新状态".into())
}

pub(crate) fn hierarchy_len_invalid() -> Error {
    Error::ValidationError("分类完整层级非法".into())
}

pub(crate) fn id_version_input_blocked() -> Error {
    Error::BusinessLogicError("所选分类不存在".into())
}

pub(crate) const IMAGE_ATTACHMENT_DUPLICATE: &str = "新品图片或附件引用重复";
pub(crate) const IMAGE_ATTACHMENT_VALIDATION: &str = "新品图片或附件数量过多";
pub(crate) fn input_brand_raw_name_blocked() -> Error {
    Error::BusinessLogicError(
        "未知品牌尚未完成匹配；如确认为无品牌商品，请明确选择“无品牌”，不要与已有品牌混用".into(),
    )
}

pub(crate) fn input_missing() -> Error {
    Error::Internal("新品冻结输入缺失".into())
}

pub(crate) const IS_SOME_AND_TEXT_CHARS_INVALID: &str = "搜索文本过长";
pub(crate) fn mapping_blocked() -> Error {
    Error::BusinessLogicError("映射字典已停用".into())
}

pub(crate) fn mapping_changed() -> Error {
    Error::ConflictError("映射字典已变化，请重新核对".into())
}

pub(crate) const MAPPING_MISMATCH: &str = "分类映射路径与所选叶分类不一致";
pub(crate) const MAPPING_MISSING: &str = "分类映射路径缺失";
pub(crate) fn mapping_required() -> Error {
    Error::Internal("分类映射必须来自真实新品生效决定".into())
}

pub(crate) const MAPPING_VALIDATION: &str = "分类映射冻结路径不完整或存在循环";
pub(crate) const NAME_SUPPLIER_VALIDATION: &str = "内部名称只允许整理首尾空白，实质变化须退回供应商确认";
pub(crate) const NODE_REVISION_INVALID: &str = "分类路径节点版本或商品类型无效";
pub(crate) fn object_changed() -> Error {
    Error::ConflictError("申请或匹配对象已变化，请重新核对".into())
}

pub(crate) const PORTAL_PRODUCT_BLOCKED: &str = "商品分类已停用";
pub(crate) const PRODUCT_CATEGORY_PATH_INCOMPATIBLE: &str = "商品分类路径与商品类型不兼容";
pub(crate) fn product_blocked() -> Error {
    Error::BusinessLogicError("分类与商品类型不兼容".into())
}

pub(crate) fn product_changed() -> Error {
    Error::ConflictError("匹配商品已变化或不可用".into())
}

pub(crate) fn product_image_invalid() -> Error {
    Error::ValidationError("商品图片过多".into())
}

pub(crate) const PRODUCT_INVALID: &str = "商品分类路径非法";
pub(crate) fn product_maintenance_changed() -> Error {
    Error::ConflictError("商品维护人主属组织已变化".into())
}

pub(crate) fn product_mapping_mismatch() -> Error {
    Error::BusinessLogicError("匹配商品的品牌或分类与内部确认映射不一致".into())
}

pub(crate) const PRODUCT_MISSING: &str = "候选商品当前资料缺失";
pub(crate) const PRODUCT_NOT_FOUND: &str = "商品分类上级不存在";
pub(crate) const PRODUCT_READ_REQUIRED: &str = "商品查重读取必须使用快照事务";
pub(crate) fn product_specification_conflict() -> Error {
    Error::ConflictError("所选商品规格或计量单位已更新，请刷新后重新核对匹配".into())
}

pub(crate) const PRODUCT_SPECIFICATION_MISSING: &str = "所选商品规格缺少基础计量单位，请补充后再匹配";
pub(crate) fn product_specification_not_found() -> Error {
    Error::ConflictError("找不到所选商品规格的版本，请刷新后重新匹配".into())
}

pub(crate) const QUANTITY_DISALLOWED: &str = "可供数量不能为负数";
pub(crate) fn resolve_product_product_missing() -> Error {
    Error::ConflictError("匹配商品当前资料缺失".into())
}

pub(crate) const RESULT_MISSING: &str = "新品生效结果缺少供给";
pub(crate) fn revision_invalid() -> Error {
    Error::ValidationError("分类完整层级身份或版本非法".into())
}

pub(crate) fn revision_mismatch() -> Error {
    Error::ValidationError("分类核对目标与完整路径版本不一致".into())
}

pub(crate) fn selection_not_found() -> Error {
    Error::BusinessLogicError("所选品牌不存在".into())
}

pub(crate) const SKU_CODE_DUPLICATE: &str = "SKU 订货编码重复";
pub(crate) const SKU_DUPLICATE: &str = "SKU 行标识重复";
pub(crate) const SKU_MAPPING_DUPLICATE: &str = "审核映射包含重复 SKU 行";
pub(crate) const SKU_MAPPING_REQUIRED: &str = "审核映射必须完整包含本次全部 SKU";
pub(crate) const SKU_MAPPING_VALIDATION: &str = "审核映射包含非本次提交的 SKU 行";
pub(crate) fn sku_mismatch() -> Error {
    Error::BusinessLogicError("匹配SKU条码不一致，须重新核对".into())
}

pub(crate) fn sku_not_found() -> Error {
    Error::NotFound("匹配SKU不存在".into())
}

pub(crate) const SKU_REQUIRED: &str = "复用已有 SKU 必须显式提供匹配决定";
pub(crate) fn sku_reservation_conflict() -> Error {
    Error::ConflictError("条码已被SKU占用，请明确匹配后重试".into())
}

pub(crate) const SKU_RESULT_DUPLICATE: &str = "新品生效结果包含重复 SKU";
pub(crate) const SKU_RESULT_MISMATCH: &str = "新品结果与明确匹配的已有 SKU 不一致";
pub(crate) const SKU_RESULT_REQUIRED: &str = "新品生效结果必须完整包含全部 SKU";
pub(crate) const SKU_RESULT_VALIDATION: &str = "新品生效结果包含非本次提交的 SKU";
pub(crate) const SKU_REVISION_MUST_BE_POSITIVE: &str = "匹配 SKU 版本必须为正数";
pub(crate) const SKU_SPECIFICATION_DISALLOWED: &str = "多条提报规格不能重复匹配同一 SKU";
pub(crate) const SKU_SPECIFICATION_VALIDATION: &str = "SKU 规格属性过多";
pub(crate) const SKU_TERMS_REQUIRED: &str = "SKU 首次供给条款不能为空且必须为对象";
pub(crate) const SKU_UNIT_REQUIRED: &str = "包装基础单位必须与 SKU 本次填写的单位一致";
pub(crate) const SKUS_LEN_VALIDATION: &str = "一张新品提报最多包含 100 个 SKU";
pub(crate) const SKUS_VALIDATION: &str = "新品至少需要一个 SKU";
pub(crate) fn source_path_confirmation_source_original_category_path_invalid() -> Error {
    Error::ValidationError("分类核对不得改写原始完整路径".into())
}

pub(crate) const SUBMISSION_ALREADY_EFFECTIVE: &str = "待确认或已生效新品不能修改或重新提交";
pub(crate) fn submission_missing() -> Error {
    Error::Internal("新品当前提交关联缺失".into())
}

pub(crate) const SUBMISSION_NOT_SUBMITTED: &str = "新品尚未提交";
pub(crate) fn submission_save_conflict() -> Error {
    Error::ConflictError("本次提交已保存分类核对决定".into())
}

pub(crate) fn submission_task_conflict() -> Error {
    Error::ConflictError("本次提交或确认任务已被处理，请刷新后查看最新状态".into())
}

pub(crate) fn submission_task_invalid() -> Error {
    Error::Internal("新品当前提交决定或任务关联无效".into())
}

pub(crate) fn supplier_mapping_changed() -> Error {
    Error::ConflictError("供应商分类映射已变化，请重新核对".into())
}

pub(crate) fn supplier_mapping_missing() -> Error {
    Error::Internal("供应商分类映射缺少内部核对事实".into())
}

pub(crate) fn supplier_owner_mismatch() -> Error {
    Error::ValidationError("供应商归属缺失".into())
}

pub(crate) fn supplier_pagination_invalid() -> Error {
    Error::ValidationError("供应商或分页参数非法".into())
}

pub(crate) fn supplier_selection_disallowed() -> Error {
    Error::BusinessLogicError("不能直接替换供应商已选择的属性字典，请退回供应商确认或核对同义关系".into())
}

pub(crate) fn supplier_specification_invalid() -> Error {
    Error::ValidationError("供应商规格尚未匹配公司商品规格，请先完成匹配".into())
}

pub(crate) const SUPPLIER_TIME_INVALID: &str = "供应商填报时间无效";
pub(crate) fn time_invalid() -> Error {
    Error::ValidationError("分类核对时间非法".into())
}

pub(crate) const TRIM_INVALID: &str = "重复匹配搜索不能为空";
pub(crate) const UNIT_MAPPING_VALIDATION: &str = "单位同义映射须明确确认本行原始基础单位含义";
pub(crate) const UNIT_QUANTITY_MUST_BE_POSITIVE: &str = "每个包装的基础单位数量必须大于零";
pub(crate) fn validate_confirmation_invalid() -> Error {
    Error::ValidationError("分类层级缺失".into())
}
