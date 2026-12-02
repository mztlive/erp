use crate::Error;

pub(crate) fn candidates_iter_any_blocked() -> Error {
    Error::BusinessLogicError("已有主体缺少当前身份资料，请先修复，不能重复建档".into())
}

pub(crate) fn contract_customer_required() -> Error {
    Error::BusinessLogicError("当前合同必须关联原客户，不能创建其它客户".into())
}

pub(crate) const CONTRACT_ERROR: &str = "合同识别超时，请稍后重试";
pub(crate) const CONTRACT_FILE_FAILED: &str = "合同文件读取失败，请稍后重试";
pub(crate) fn contract_file_unavailable() -> Error {
    Error::NotFound("合同源文件不可用".into())
}

pub(crate) fn contract_missing() -> Error {
    Error::ValidationError("缺少合同目标".into())
}

pub(crate) fn contract_not_found() -> Error {
    Error::NotFound("原合同不存在".into())
}

pub(crate) fn contract_revision_disallowed() -> Error {
    Error::ConflictError("合同新版本不得更换我方签约主体".into())
}

pub(crate) fn contract_revision_mismatch() -> Error {
    Error::ConflictError("合同版本、编号、客户或结算主体不一致，请核对原合同".into())
}

pub(crate) fn contract_sales_order_mismatch() -> Error {
    Error::BusinessLogicError("合同对方主体与当前销售单客户不一致，请上传同一客户的合同".into())
}

pub(crate) fn contract_settlement_missing() -> Error {
    Error::BusinessLogicError("原合同结算主体缺少当前资料".into())
}

pub(crate) fn contract_settlement_unavailable() -> Error {
    Error::BusinessLogicError("原合同结算主体不可用，请先维护主体".into())
}

pub(crate) fn contract_task_forbidden() -> Error {
    Error::Forbidden("合同识别任务不属于当前账号".into())
}

pub(crate) fn customer_blocked() -> Error {
    Error::BusinessLogicError("对应客户已停用，请先启用客户资料".into())
}

pub(crate) fn customer_delete_blocked() -> Error {
    Error::BusinessLogicError("对应客户已删除，请先恢复客户资料".into())
}

pub(crate) fn customer_duplicate() -> Error {
    Error::ValidationError("新建企业客户需确认统一社会信用代码，防止重复建档".into())
}

pub(crate) fn customer_not_found() -> Error {
    Error::BusinessLogicError("未找到对应客户，请核对或确认创建客户后归档".into())
}

pub(crate) fn delete_blocked() -> Error {
    Error::BusinessLogicError("已有主体已停用或删除，请先恢复，不能重复建档".into())
}

pub(crate) fn execute_result_missing() -> Error {
    Error::Internal("识别结果缺少提取信息".into())
}

pub(crate) const EXTRACTION_TOO_LARGE: &str = "EXTRACTION_TOO_LARGE";
pub(crate) const FIELD_RESULT_FAILED: &str = "字段提取结果异常，请联系管理员";
pub(crate) const FILE_CHANGED: &str = "原文件内容已变化，请重新上传";
pub(crate) fn match_all_result_missing() -> Error {
    Error::ValidationError("缺少识别结果".into())
}

pub(crate) fn ocr_result_missing() -> Error {
    Error::Internal("识别结果缺少 OCR".into())
}

pub(crate) fn party_identity_contract_settlement_unavailable() -> Error {
    Error::BusinessLogicError("原合同结算主体资料不可用".into())
}

pub(crate) fn pdf_failed() -> Error {
    Error::Internal("PDF 检查失败".into())
}

pub(crate) const RECOGNITION_TIMEOUT: &str = "RECOGNITION_TIMEOUT";
pub(crate) fn require_source_contract_file_unavailable() -> Error {
    Error::BusinessLogicError("合同源文件不可用，请重新上传".into())
}

pub(crate) const RESULT_MISSING: &str = "归档结果缺失";
pub(crate) fn revision_parent_contract_not_found() -> Error {
    Error::NotFound("合同不存在".into())
}

pub(crate) const SOURCE_CHANGED: &str = "SOURCE_CHANGED";
pub(crate) const SOURCE_UNAVAILABLE: &str = "SOURCE_UNAVAILABLE";

pub(crate) fn own_company_unmatched() -> Error {
    Error::BusinessLogicError("未匹配到启用的我方公司，请选择已维护的我方签约主体".into())
}

pub(crate) fn own_company_matching_failed(message: &str) -> Error {
    Error::BusinessLogicError(format!("我方签约主体：{}", message))
}
