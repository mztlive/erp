use crate::Error;

pub(crate) const CODE_CREDIT_AS_DEREF_ERROR: &str = "未找到对应主体，请核对名称或确认创建客户";
pub(crate) fn contract_conflict() -> Error {
    Error::ConflictError("合同正在识别，请稍后查看结果".into())
}

pub(crate) const CONTRACT_EXCEEDED: &str = "合同页数不完整或超过 200 页，请检查文件";
pub(crate) const IDENTITY_CONFLICT: &str = "IDENTITY_CONFLICT";
pub(crate) fn import_request_conflict() -> Error {
    Error::ConflictError("导入请求已用于另一份文件或业务上下文，请重新发起导入".into())
}

pub(crate) fn import_request_invalid() -> Error {
    Error::ValidationError("导入请求无效，请刷新后重试".into())
}

pub(crate) fn import_task_not_found_or_inaccessible() -> Error {
    Error::NotFound("导入任务不存在或无权查看".into())
}

pub(crate) const INVALID_CONFIRMATION: &str = "INVALID_CONFIRMATION";
pub(crate) const INVALID_PDF: &str = "INVALID_PDF";
pub(crate) const MASTER_AMBIGUOUS: &str = "MASTER_AMBIGUOUS";
pub(crate) const MASTER_NOT_FOUND: &str = "MASTER_NOT_FOUND";
pub(crate) const NAME_DATA_UNAVAILABLE: &str = "名称对应多个主数据，无法自动选择，请先整理主数据";
pub(crate) const OCR_METADATA: &str = "OCR_METADATA";
pub(crate) const PAGE_COVERAGE: &str = "PAGE_COVERAGE";
pub(crate) const PAGE_UNREADABLE: &str = "PAGE_UNREADABLE";
pub(crate) const PDF_CONTRACT_EXCEEDED: &str = "请上传未加密且不超过 200 页的合同 PDF";
pub(crate) const PDF_PARSE_UNAVAILABLE: &str = "PDF 无法解析，请上传完整文件";
pub(crate) fn result_revision_changed() -> Error {
    Error::ConflictError("识别结果或版本已变化，请刷新后确认".into())
}

pub(crate) const SERVICE_REVISION_ERROR: &str = "识别服务未返回版本信息，请联系管理员";
pub(crate) fn status_next_conflict() -> Error {
    Error::ConflictError("识别阶段已变化，请刷新查看结果".into())
}

pub(crate) fn task_conflict() -> Error {
    Error::ConflictError("任务未在识别中，请刷新查看结果".into())
}

pub(crate) fn task_mismatch() -> Error {
    Error::ConflictError("此任务已归档，确认内容不一致，请刷新查看结果".into())
}

pub(crate) const USIZE_TRY_FROM_PAGE_ERROR: &str = "页面无法完整识别，请上传清晰、完整的合同";
pub(crate) const VERSION_FIELDS_VALUES_ERROR: &str = "确认内容无效，请检查字段或刷新重试";

pub(crate) fn identity_credit_mismatch(legal_name: &str, existing: &str, name: &str, code: &str) -> String {
    format!(
        "系统已有“{}”的主体档案，登记的统一社会信用代码为“{existing}”；本次为“{name}”填写的是“{code}”，两者不一致，暂不能继续导入。请核对合同原文；填写有误请修改导入信息，已有档案有误请联系管理员核实更正",
        legal_name,
    )
}

pub(crate) fn identity_credit_missing(legal_name: &str, code: &str) -> String {
    format!(
        "系统已有“{}”的主体档案，但未登记统一社会信用代码；本次填写的是“{code}”，暂时无法确认是否为同一主体。请联系管理员核实并补全已有档案后重试",
        legal_name,
    )
}

pub(crate) fn identity_credit_ambiguous(name: &str, code: &str) -> String {
    format!(
        "系统查到多个相关主体档案，但均未登记本次为“{name}”填写的信用代码“{code}”，无法确定对应关系。请核对填写内容；确认无误后，请联系管理员核实已有档案"
    )
}

pub(crate) const SUPPORTED_INVOICE_TYPE_REQUIRED: &str = "请选择支持的开票类型";

pub(crate) const SUPPORTED_TAX_POINT_REQUIRED: &str = "请选择支持的税率";

pub(crate) const VALIDITY_END_BEFORE_START: &str = "有效期止不能早于生效日期";

pub(crate) const CONTRACT_FIELD_REQUIRED: &str = "合同缺少必需信息，请补充后确认";

pub(crate) const CONTRACT_DATE_INVALID: &str = "日期格式无效，请填写有效日期";

pub(crate) const SUPPORTED_PAYMENT_TERMS_REQUIRED: &str = "请选择支持的付款条件";
