use crate::Error;

pub(crate) fn field_disallowed() -> Error {
    Error::ValidationError("差异字段不能重复".into())
}

pub(crate) fn image_required() -> Error {
    Error::ValidationError("编辑图片必须是当前可选的已归档素材".into())
}

pub(crate) fn product_field_invalid() -> Error {
    Error::ValidationError("商品资料字段类型或内容无效".into())
}

pub(crate) fn product_source_changed() -> Error {
    Error::ConflictError("商品或来源资料已变化，请重新比较".into())
}

pub(crate) fn product_specification_changed() -> Error {
    Error::ConflictError("商品规格已变化，请重新比较".into())
}

pub(crate) fn product_supplier_forbidden() -> Error {
    Error::Forbidden("仅可选用当前商品或本次已核验的供应商图片".into())
}

pub(crate) fn selection_field_invalid() -> Error {
    Error::ValidationError("请选择需要确认的差异字段".into())
}

pub(crate) fn submission_number_conflict() -> Error {
    Error::ConflictError("本次提交编号已用于其他差异确认操作，请刷新后重新提交".into())
}

pub(crate) fn supplier_image_blocked() -> Error {
    Error::BusinessLogicError("供应商图片尚未核验或归档，请保留公司版本或先完成素材核验".into())
}

pub(crate) fn validate_decisions_conflict() -> Error {
    Error::ConflictError("差异已变化，请重新比较".into())
}

pub(crate) fn validate_decisions_invalid() -> Error {
    Error::ValidationError("编辑后确认必须填写内容".into())
}

// 公司资料与供应商来源合并阻断。
pub(crate) const SUPPLIER_IMAGES_REQUIRE_VERIFICATION: &str =
    "供应商图片尚未核验或归档，请保留公司版本或先完成素材核验";

pub(crate) fn company_field_capacity_exceeded(field: &str, max: usize) -> String {
    format!("供应商{field}超过公司字段的{max}字限制，请编辑整理后确认；完整来源资料已保留")
}
