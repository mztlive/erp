use erp_supply::ports::connector::common::ConnectorError;

use crate::mapping;

pub(crate) fn funds_account_unverified() -> ConnectorError {
    mapping("京东资金账号、业务码、币种或时间口径尚未核实")
}

pub(crate) fn funds_read_mismatch() -> ConnectorError {
    mapping("京东资金读取账号或加密证据配置不一致")
}

pub(crate) fn funds_evidence_failed() -> ConnectorError {
    mapping("资金证据指纹初始化失败")
}

pub(crate) fn funds_source_failed() -> ConnectorError {
    mapping("京东资金来源证据加密失败")
}

pub(crate) fn funds_query_invalid() -> ConnectorError {
    mapping("京东资金查询窗口或分页上限无效")
}

pub(crate) fn funds_query_exceeded() -> ConnectorError {
    mapping("资金查询游标超过允许大小")
}

pub(crate) fn funds_query_cursor_invalid() -> ConnectorError {
    mapping("资金查询游标无效")
}

pub(crate) fn funds_query_mismatch() -> ConnectorError {
    mapping("资金查询游标与账号、窗口或页大小不一致")
}

pub(crate) fn funds_query_failed() -> ConnectorError {
    mapping("资金查询检查点编码失败")
}

pub(crate) fn funds_account_invalid() -> ConnectorError {
    mapping("资金账户时间口径无效")
}

pub(crate) fn funds_scope_out_of_range() -> ConnectorError {
    mapping("资金页码超出范围")
}

pub(crate) fn funds_pagination_mismatch() -> ConnectorError {
    mapping("京东资金分页与冻结请求不一致")
}

pub(crate) fn funds_page_count_overflow() -> ConnectorError {
    mapping("资金总页数超限")
}

pub(crate) fn funds_funds_pagination_mismatch() -> ConnectorError {
    mapping("京东资金分页总数不一致")
}

pub(crate) fn funds_pagination_overflow() -> ConnectorError {
    mapping("资金分页位置超限")
}

pub(crate) fn funds_pagination_invalid() -> ConnectorError {
    mapping("京东资金分页存在缺项，保留原检查点继续核实")
}

pub(crate) fn funds_pagination_quantity_invalid() -> ConnectorError {
    mapping("资金分页数量无效")
}

pub(crate) fn funds_pagination_quantity_overflow() -> ConnectorError {
    mapping("资金分页数量超限")
}

pub(crate) fn funds_balance_invalid() -> ConnectorError {
    mapping("京东资金余额字段无效")
}

pub(crate) fn deposit_balance_missing() -> ConnectorError {
    mapping("京东未提供预存款余额，不能以账期或金采额度替代")
}

pub(crate) fn deposit_balance_precision() -> ConnectorError {
    mapping("京东预存款余额精度或金额无效")
}

pub(crate) const FUNDS_ACCOUNT_UNVERIFIED_CODE: &str = "JD_VOP_FUNDS_ACCOUNT_UNVERIFIED";

pub(crate) const FUNDS_STABLE_ID_MISSING_CODE: &str = "JD_VOP_FUNDS_STABLE_ID_MISSING";

pub(crate) const FUNDS_ORDER_ID_MISSING_CODE: &str = "JD_VOP_FUNDS_ORDER_ID_MISSING";

pub(crate) const FUNDS_BUSINESS_CODE_MISSING_CODE: &str = "JD_VOP_FUNDS_BUSINESS_CODE_MISSING";

pub(crate) const FUNDS_BUSINESS_CODE_UNKNOWN_CODE: &str = "JD_VOP_FUNDS_BUSINESS_CODE_UNKNOWN";

pub(crate) const FUNDS_AMOUNT_INVALID_CODE: &str = "JD_VOP_FUNDS_AMOUNT_INVALID";

pub(crate) const FUNDS_AMOUNT_SIGN_UNVERIFIED_CODE: &str = "JD_VOP_FUNDS_AMOUNT_SIGN_UNVERIFIED";

pub(crate) const FUNDS_TIME_UNVERIFIED_CODE: &str = "JD_VOP_FUNDS_TIME_UNVERIFIED";

pub(crate) const FUNDS_TIME_OUTSIDE_WINDOW_CODE: &str = "JD_VOP_FUNDS_TIME_OUTSIDE_WINDOW";
