use crate::Error;

pub(crate) const ACCOUNT_DISALLOWED: &str = "银行账户不能同时替换和清空";
pub(crate) const ADDRESS_DISALLOWED: &str = "经营地址不能同时替换和清空";
pub(crate) const BUILD_CREATION_RATING_SUPPLIER_INVALID: &str = "请填写供应商评级信息";
pub(crate) const CERTIFICATE_NUMBER_REQUIRED: &str = "证书编号不能为空";
pub(crate) const CERTIFICATE_NUMBER_TOO_LONG: &str = "证书编号过长";
pub(crate) const CLEAR_TAX_PROFILE_TAX_NO_AS_DEREF_INVALID: &str = "税务档案不能同时替换和清空";
pub(crate) const CONFIGURATION_QUANTITY_MISMATCH: &str = "资质适用能力与关联配置数量不一致，请核对后重试";
pub(crate) const CONTACT_DISALLOWED: &str = "联系人不能同时替换和清空";
pub(crate) const CURRENT_SCORE_INVALID: &str = "合作中评分必须在 0–100 百分制区间内";
pub(crate) const END_DATE_REQUIRED: &str = "生效结束日期必须晚于生效开始日期";
pub(crate) fn ensure_offering_with_port_blocked() -> Error {
    Error::BusinessLogicError("该供给能力缺少当前资料，请先维护供应商档案".into())
}

pub(crate) fn ensure_qualified_with_port_supplier_not_found() -> Error {
    Error::BusinessLogicError("供应商能力不存在".into())
}

pub(crate) const ENSURE_REPLAYABLE_SUBMISSION_SUPPLIER_INVALID: &str =
    "本次提交标识已用于其他供应商操作，请刷新页面后重试";
pub(crate) const EXPIRY_CUTOFF_INVALID: &str = "无法计算资质到期筛选窗口";
pub(crate) const HANDOVER_ORGANIZATION_REQUIRED: &str = "目标业务组织不能为空";
pub(crate) const INITIAL_SCORE_INVALID: &str = "期初评分必须在 0–100 百分制区间内";
pub(crate) const INPUT_REQUESTED_MAP_GET_INVALID: &str = "资质适用能力不存在";
pub(crate) const INVOICE_REQUIRED: &str = "发票税点必须在 [0, 1) 区间内（如 0.13 表示 13%）";
pub(crate) fn load_detail_facts_supplier_not_found() -> Error {
    Error::NotFound("供应商关联的企业主体不存在".into())
}

pub(crate) const MAINTENANCE_INVALID: &str = "目标已是当前维护人，无需交接";
pub(crate) fn maintenance_owner_invalid() -> Error {
    Error::ValidationError("请先维护负责人的有效主属组织".into())
}

pub(crate) const MAINTENANCE_REQUIRED: &str = "目标维护人不能为空";
pub(crate) const MAINTENANCE_TOO_LONG: &str = "目标维护人标识过长";
pub(crate) const NUMBER_DISALLOWED: &str = "同类资质编号不能重复";
pub(crate) const ORGANIZATION_REQUIRED: &str = "目标业务组织不能为空";
pub(crate) const ORGANIZATION_TOO_LONG: &str = "目标业务组织标识过长";
pub(crate) const OWNER_INVALID: &str = "目标已是当前能力负责人，无需交接";
pub(crate) const OWNER_REQUIRED: &str = "目标能力负责人不能为空";
pub(crate) const OWNER_TOO_LONG: &str = "目标能力负责人标识过长";
pub(crate) const PARSE_PERIODIC_PAYMENT_MISSING: &str = "周期付款条件缺少付款天数";
pub(crate) const PAYMENT_DISALLOWED: &str = "付款天数不能超过 366 天";
pub(crate) const PAYMENT_INVALID: &str = "周期付款条件无效";
pub(crate) const PAYMENT_MISSING: &str = "付款条件缺少可计算规则，请在供应商资料中选择具体付款条件";
pub(crate) const PAYMENT_REQUIRED: &str = "付款天数必须是整数";
pub(crate) const PAYMENT_TOO_LONG: &str = "付款条件内容过长，请精简后重试";
pub(crate) fn permission_resource_invalid() -> Error {
    Error::ValidationError("权限资源与对象访问器不符".into())
}

pub(crate) const QUALIFICATION_CAPABILITY_CODES_ITER_INVALID: &str =
    "资质关联的供给能力尚未启用，请先启用或重新选择";
pub(crate) fn read_supplier_unreadable() -> Error {
    Error::ValidationError("当前无法读取一致的供应商列表，请刷新后重试".into())
}

pub(crate) const REASON_CHANGED: &str = "变更原因不能为空";
pub(crate) const REASON_CHANGED_TOO_LONG: &str = "变更原因过长";
pub(crate) const REVISION_DATE_REQUIRED: &str = "新评估版本生效日期必须晚于当前版本生效日期";
pub(crate) const REVISION_DATE_UNAVAILABLE: &str = "评估版本生效日期无法计算前一日";
pub(crate) const REVISION_INVALID: &str = "期初评分只在首次合作版本填写";
pub(crate) fn revision_not_found() -> Error {
    Error::BusinessLogicError("找不到该供给能力的版本，请核对供应商档案".into())
}

pub(crate) const SELECTION_OWNER_INVALID: &str = "请为该供给能力选择负责人";
pub(crate) const SELECTION_PAYMENT_NORMALIZE_REQUIRED_TEXT: &str = "请选择付款条件";
pub(crate) const SETTLEMENT_INVALID: &str = "结算周期无效";
pub(crate) const SETTLEMENT_PAYMENT_MISMATCH: &str = "结算方式与付款条件不一致，请重新选择";
pub(crate) const SETTLEMENT_TOO_LONG: &str = "结算条件标识过长，请重新选择结算条件";
pub(crate) const START_DATE_REQUIRED: &str = "资质生效开始日期不能为空";
pub(crate) const SUBMISSION_NUMBER_MISSING: &str = "缺少本次操作的提交编号，请重新发起操作";
pub(crate) const SUBMISSION_SUPPLIER_INVALID: &str =
    "本次提交标识已用于不同的供应商资料保存，请刷新页面后重试";
pub(crate) const SUBMISSION_TOO_LONG: &str = "提交标识过长，请刷新页面后重试";
pub(crate) const SUBMISSION_VALIDATION_INVALID: &str = "提交校验标识格式无效，请刷新页面后重试";
pub(crate) const SUPPLIER_CONFIGURATION_MISMATCH: &str = "供应商能力与能力配置数量不一致，请核对后重试";
pub(crate) const SUPPLIER_CONTRACT_NOT_EFFECTIVE: &str =
    "供应商该项能力的合同有效期未核实、未生效或已到期，请先维护有效合同";
pub(crate) const SUPPLIER_DISALLOWED: &str = "供应商能力不能重复";
pub(crate) fn supplier_invalid() -> Error {
    Error::ValidationError("供应商总数超限".into())
}

pub(crate) const SUPPLIER_LIMIT_INVALID: &str = "供应商资料修订号已达上限";
pub(crate) const SUPPLIER_MAINTENANCE_MISSING: &str = "供应商缺少维护人或业务组织，请先交接或补录";
pub(crate) const SUPPLIER_MAINTENANCE_REQUIRED: &str = "供应商维护人不能为空";
pub(crate) const SUPPLIER_MAINTENANCE_TOO_LONG: &str = "供应商维护人标识过长";
pub(crate) const SUPPLIER_MISSING: &str = "缺少供应商评级信息，请刷新后重试";
pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商不存在".into())
}

pub(crate) const SUPPLIER_NUMBER_REQUIRED: &str = "供应商编号不能为空";
pub(crate) const SUPPLIER_NUMBER_TOO_LONG: &str = "供应商编号过长";
pub(crate) const SUPPLIER_ORGANIZATION_REQUIRED: &str = "供应商业务组织不能为空";
pub(crate) const SUPPLIER_ORGANIZATION_TOO_LONG: &str = "供应商业务组织标识过长";
pub(crate) const SUPPLIER_OWNER_REQUIRED: &str = "负责人不能为空";
pub(crate) const SUPPLIER_OWNER_TOO_LONG: &str = "负责人标识过长";
pub(crate) fn supplier_product_blocked() -> Error {
    Error::BusinessLogicError("该供应商未启用此类商品所需的供给能力，请调整供应商能力或另选供应商".into())
}

pub(crate) const SUPPLIER_QUANTITY_MISMATCH: &str = "供应商资质与资质信息数量不一致，请核对后重试";
pub(crate) fn supplier_query_limit_exceeded() -> Error {
    Error::ValidationError("供应商查询超过上限，请收窄搜索或负责人条件".into())
}

pub(crate) const SUPPLIER_SAVE_MISSING: &str = "供应商资料保存结果不完整或缺少变更原因，请核对后重试";
pub(crate) fn system_time_invalid() -> Error {
    Error::Internal("系统时间非法".into())
}

pub(crate) const TAX_RATE_DISALLOWED: &str = "常用进项税率不能超过 32 项";
pub(crate) const TAX_RATE_FIELD_MISMATCH: &str = "常用进项税率与旧税率字段不一致";
pub(crate) const UPDATE_REVISION_CONFLICT: &str = "当前资料已有更新版本，请刷新核对后再试";
pub(crate) const UPDATE_REVISION_INVALID: &str = "当前资料已有更新版本，请刷新核对后再试";

pub(crate) const SUPPLIER_BUSINESS_DATE: &str = "supplier business date";
pub(crate) const SUPPLIER_EXPIRY_CUTOFF: &str = "supplier expiry cutoff";
pub(crate) const SUPPLIER_REVISION_NUMBER: &str = "supplier revision number";
