use crate::Error;

pub(crate) const ATTACHMENT_FILE_INVALID: &str =
    "附件列含文件引用，请在供应商资料中通过文件上传登记，不能仅导入文件名称";
pub(crate) const CELL_INVALID: &str = "授权书有效期需随授权书资料登记，请先补齐该项资料";
pub(crate) const CELLS_ITER_ANY_INVALID: &str = "单元格内容过长";
pub(crate) const CONTRACT_NUMBER_MISSING: &str = "合同有效期已填写但缺少合同编号";
pub(crate) const IMPORT_INVALID: &str = "评估资料缺少有效评级（A–D）";
pub(crate) const INVALID_SCORE: &str = "评分必须是 0–100 的整数";
pub(crate) const IMPORT_TAX_RATES_INVOICE_INVALID: &str = "发票税点格式无效";
pub(crate) fn invoice_invalid() -> Error {
    Error::ValidationError("发票税点格式无效".into())
}

pub(crate) const INVOICE_UNAVAILABLE: &str = "发票类型无法识别";
pub(crate) const LINE_NO_INVALID: &str = "填写联行号时须同时填写银行账号与开户行";
pub(crate) const PAYMENT_MISSING: &str = "公司签约主体和付款主体均缺失";
pub(crate) fn rating_invalid() -> Error {
    Error::ValidationError("评估资料缺少合作中评分".into())
}

pub(crate) const READ_UNAVAILABLE: &str = "工作簿包含无法安全读取的单元格，请检查预览错误";
pub(crate) fn score_invalid() -> Error {
    Error::ValidationError("评分必须是 0–100 的整数".into())
}

pub(crate) const SETTLEMENT_UNAVAILABLE: &str =
    "结算方式无法识别，请使用预付款、现结、周结、月结、季结、半年结或年结";
pub(crate) const TEMPLATE_DATA_INVALID: &str = "模板应包含 23 或 24 列，并保留数据行号";
