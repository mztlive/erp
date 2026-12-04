use erp_query_error::Error;

pub fn customer_receipt_not_found() -> Error {
    Error::NotFound("客户回款单不存在".into())
}
