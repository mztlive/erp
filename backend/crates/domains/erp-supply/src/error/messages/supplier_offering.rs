use crate::Error;

pub(crate) fn command_missing() -> Error {
    Error::Internal("修订命令缺少已授权供给".into())
}

pub(crate) const COMMAND_RECEIPT_MISMATCH: &str = "供给命令回执与目标不匹配";
pub(crate) const COMMAND_REQUIRED: &str = "命令操作不能为空";
pub(crate) const COMMAND_RESULT_FAILED: &str = "供给命令结果序列化失败";
pub(crate) const COMMAND_RESULT_REQUIRED: &str = "命令结果不能为空";
pub(crate) const COMMAND_TOO_LONG: &str = "命令操作过长";
pub(crate) const CURRENT_REVISION_NO_EXPECTED_REVISION_NO_INVALID: &str = "供给修订号不一致";
pub(crate) const DATA_BULK_MINIMUM_ORDER_QUANTITY_IS_SOME_AND_INVALID: &str = "集采起订量必须为正";
pub(crate) const END_START_REQUIRED: &str = "有效期结束必须晚于开始";
pub(crate) const ENSURE_PRICE_PAIRS_INVALID: &str = "集采供给价、含税换算与起订量必须同时提供或同时缺失";
pub(crate) const ENSURE_SOURCE_CONNECTION_REQUIRES_ELIGIBLE_STATE: &str =
    "只有供应商平台同步的供给可以关联供应商平台连接";
pub(crate) const HANDOVER_MAINTENANCE_PRIMARY_ORGANIZATION_MISSING: &str =
    "维护人缺少有效主属组织，请先维护组织成员关系";
pub(crate) const HANDOVER_MAINTENANCE_REQUIRED: &str = "目标维护人不能为空";
pub(crate) const HANDOVER_MAINTENANCE_TOO_LONG: &str = "目标维护人过长";
pub(crate) const LIMIT_INVALID: &str = "供给修订号已达到上限";
pub(crate) fn maintainer_org_maintenance_primary_organization_missing() -> Error {
    Error::BusinessLogicError("维护人缺少有效主属组织，请先维护组织成员关系".into())
}

pub(crate) const MAINTENANCE_INVALID: &str = "目标已是当前维护人，无需交接";
pub(crate) fn maintenance_primary_organization_missing() -> Error {
    Error::BusinessLogicError("供给缺少维护人或主属组织，请先交接".into())
}

pub(crate) fn maintenance_required() -> Error {
    Error::ValidationError("供给维护人不能为空".into())
}

pub(crate) const MAINTENANCE_TOO_LONG: &str = "供给维护人过长";
pub(crate) const ORGANIZATION_TOO_LONG: &str = "供给业务组织过长";
pub(crate) fn parse_bulk_terms_invalid() -> Error {
    Error::ValidationError("集采供给价和起订量不能为空".into())
}

pub(crate) fn procurement_supplier_invalid() -> Error {
    Error::ValidationError("采购供给价由供应商同步，不可手工修改，请刷新报价".into())
}

pub(crate) fn procurement_tax_rate_required() -> Error {
    Error::ValidationError("采购税率必须与供应商已核实税率一致".into())
}

pub(crate) fn purchase_quote_supplier_procurement_disallowed() -> Error {
    Error::ValidationError("供应商采购报价不能为负数".into())
}

pub(crate) fn purchase_quote_supplier_procurement_invalid() -> Error {
    Error::ValidationError("供应商尚未提供采购报价，请同步报价后再入库".into())
}

pub(crate) const QUANTITY_DISALLOWED: &str = "可供数量不能为负";
pub(crate) const RESULT_READ_FAILED: &str = "原操作结果读取异常，请刷新后核对";
pub(crate) fn retain_api_observation_requires_eligible_state() -> Error {
    Error::ValidationError("只有供应商平台同步的供给可以沿用来源核验时间".into())
}

pub(crate) fn revision_changed() -> Error {
    Error::ConflictError("供给责任或版本已变化，请刷新后重试".into())
}

pub(crate) fn revision_conflict() -> Error {
    Error::ConflictError("供给版本已经变化，请刷新后重新保存".into())
}

pub(crate) const REVISION_DATE_REQUIRED: &str = "预填时区/日历版本必须与预填业务日期同时提供";
pub(crate) const REVISION_LIMIT_INVALID: &str = "供给版本已达到上限";
pub(crate) fn sku_supplier_conflict() -> Error {
    Error::ConflictError("该供应商 SKU 已登记供给".into())
}

pub(crate) const SKU_SUPPLIER_REQUIRED: &str = "供应商 SKU 编码不能为空";
pub(crate) const SKU_SUPPLIER_TOO_LONG: &str = "供应商 SKU 编码过长";
pub(crate) const SOURCE_TIME_INVALID: &str = "可供来源时间早于当前数据";
pub(crate) const START_REQUIRED: &str = "修订号必须从 1 开始";
pub(crate) fn status_conflict() -> Error {
    Error::ConflictError("可供状态已经变化，请刷新后重新保存".into())
}

pub(crate) fn status_not_found() -> Error {
    Error::NotFound("供给可供状态不存在".into())
}

pub(crate) const STATUS_REVISION_MISMATCH: &str = "可供状态版本不一致，请刷新供给资料后重试";
pub(crate) const STATUS_UPDATE_RESTRICTED: &str = "可供状态只能更新到原供给记录，请核对所选供给";
pub(crate) const STATUS_UPDATE_UNAVAILABLE: &str = "此供给的可供状态无法继续更新，请联系支持人员";
pub(crate) const SUBMISSION_MISMATCH: &str = "本次供给操作与之前提交的内容不一致，请先查询原操作结果";
pub(crate) const SUBMISSION_VALIDATION_INVALID: &str = "提交校验标识格式无效，请刷新页面后重试";
pub(crate) const SUBMISSION_VALIDATION_REQUIRED: &str = "提交校验标识不能为空";
pub(crate) const SUBMISSION_VALIDATION_TOO_LONG: &str = "提交校验标识过长";
pub(crate) fn supplier_catalog_missing() -> Error {
    Error::ValidationError("供应商平台供给缺少对应的供应商目录，请先同步商品".into())
}

pub(crate) fn supplier_connection_not_found() -> Error {
    Error::NotFound("供应商平台连接不存在，请重新选择有效连接".into())
}

pub(crate) const SUPPLIER_CONNECTION_REQUIRED: &str = "供应商平台同步的供给必须关联供应商平台连接";
pub(crate) fn supplier_disallowed() -> Error {
    Error::ValidationError("供应商尚未提供集采报价和起订量，不能手工补填，请等待供应商更新报价".into())
}

pub(crate) const SUPPLIER_INVENTORY_UNSUPPORTED: &str =
    "供应商平台同步的库存和可供状态不支持手动修改，请暂停供给以停止业务使用";
pub(crate) fn supplier_offering_invalid() -> Error {
    Error::ValidationError("集采供给价和起订量必须同时提供或同时缺失".into())
}

pub(crate) const SUPPLIER_OFFERING_MAINTENANCE_PRIMARY_ORGANIZATION_MISSING: &str =
    "维护人缺少有效主属组织，请先维护组织成员关系";
pub(crate) const SUPPLIER_OFFERING_MAINTENANCE_REQUIRED: &str = "供给维护人不能为空";
pub(crate) fn supplier_offering_supplier_procurement_invalid() -> Error {
    Error::ValidationError("供应商采购报价格式无效".into())
}

pub(crate) fn supplier_procurement_changed() -> Error {
    Error::ValidationError("供应商采购限制或报价上下文已变化，请刷新后再入库".into())
}

pub(crate) const SUPPLIER_PROCUREMENT_DISALLOWED: &str = "供应商已核实采购税率不允许手工修改";
pub(crate) fn supplier_procurement_invalid() -> Error {
    Error::ValidationError("仅供应商平台同步的供给允许同步采购报价".into())
}

pub(crate) const SUPPLIER_PURCHASE_PRICE_DISALLOWED: &str =
    "供应商平台提供的采购价格和集采条件不允许手工修改";
pub(crate) fn supplier_source_connection_missing() -> Error {
    Error::ValidationError("供应商平台供给缺少来源连接，请重新选择".into())
}

pub(crate) fn supplier_source_missing() -> Error {
    Error::ValidationError("供应商平台供给缺少来源商品编号，请重新同步".into())
}

pub(crate) fn supplier_terms_missing() -> Error {
    Error::BusinessLogicError("供应商平台供给缺少当前条款，请刷新后重试".into())
}

pub(crate) fn supplier_terms_not_found() -> Error {
    Error::NotFound("供应商平台供给当前条款不存在，请刷新后重试".into())
}

pub(crate) const TEMPLATE_NAME_NORMALIZE_REQUIRED_TEXT: &str = "请填写模板名称";
pub(crate) const TEMPLATE_NAME_TOO_LONG: &str = "模板名称过长";
pub(crate) fn template_supplier_invalid() -> Error {
    Error::ValidationError("配送模板不属于所选供应商".into())
}

pub(crate) const TIME_DATA_INVALID: &str = "可供观察时间早于当前数据";
pub(crate) fn update_missing() -> Error {
    Error::Internal("可供更新缺少已授权供给".into())
}

pub(crate) const UPDATE_REQUIRED: &str = "可供更新人不能为空";
