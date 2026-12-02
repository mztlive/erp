use crate::Error;

pub(crate) fn bytes_len_invalid() -> Error {
    Error::ValidationError("工作簿不能为空且不得超过 5 MiB".into())
}

pub(crate) fn command_code_unavailable() -> Error {
    Error::Internal("命令身份无法编码".into())
}

pub(crate) fn command_command_key_len_invalid() -> Error {
    Error::ValidationError("操作号须为 1 至 128 字符".into())
}

pub(crate) fn customer_import_conflict() -> Error {
    Error::ConflictError("同一操作号已用于其他客户的导入".into())
}

pub(crate) const DATE_SYSTEM_UNSUPPORTED: &str = "报价表不支持 1904 日期系统，请使用原模板";
pub(crate) fn import_command_unavailable() -> Error {
    Error::Internal("导入命令无法编码".into())
}

pub(crate) fn import_handle_conflict() -> Error {
    Error::ConflictError("该导入预览已被处理，请刷新列表后查看结果".into())
}

pub(crate) fn import_not_found_or_unavailable() -> Error {
    Error::NotFound("导入预览不存在或不可用".into())
}

pub(crate) const PARSE_INVALID: &str = "工作簿不能为空且不得超过 5 MiB";
pub(crate) fn parse_task_failed() -> Error {
    Error::Internal("工作簿解析任务失败".into())
}

pub(crate) const PRODUCT_DISALLOWED: &str = "商品行及实际填写的配送行每次均不得超过 2000 行";
pub(crate) fn product_unit_not_found() -> Error {
    Error::ConflictError("商品不存在或不可选用，或当前修订及单位已变化，请重新预览".into())
}

pub(crate) const ROWS_ITER_FLAT_MAP_INVALID: &str = "报价表不能包含公式，请先转换为值";
pub(crate) fn selection_missing() -> Error {
    Error::ValidationError("选品页第 2 行表头缺失，请使用公司商品池导出文件".into())
}

pub(crate) fn selection_product_disallowed() -> Error {
    Error::ValidationError("选品页每次不得超过 2000 个商品，请减少后重新导入".into())
}

pub(crate) const SELECTION_PRODUCT_INVALID: &str = "只接受选品（或商品清单）、配送需求、填写说明三个工作表";
pub(crate) const SHEET_HYPERLINKS_INVALID: &str = "报价表不能包含超链接";
pub(crate) const SHEET_PATHS_SELECTION_PRODUCT_INVALID: &str =
    "须包含选品（或商品清单）、配送需求及填写说明三个工作表";
pub(crate) const SHEETS_GET_IS_SOME_AND_INVALID: &str = "填写说明含公式，请先转换为值";
pub(crate) fn spu_sku_invalid() -> Error {
    Error::ValidationError("请保留选品页的商品名称、SKU 编号、SPU 编号、需求数量及隐藏的配送关联列".into())
}

pub(crate) const TEMPLATE_REVISION_MISMATCH: &str =
    "填写说明第 1 行模板版本与工作表不匹配，请使用当前导出文件";
pub(crate) const XLSX_FILE_INVALID: &str = "报价表须为 1 至 20 MiB 的 XLSX 文件";
pub(crate) fn xlsx_selection_exceeded() -> Error {
    Error::ValidationError("请选择非空且不超过 5 MiB 的 XLSX 文件".into())
}

pub(crate) fn xlsx_selection_invalid() -> Error {
    Error::ValidationError("请选择 .xlsx 客户选品工作簿".into())
}
