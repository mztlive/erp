use crate::Error;

pub(crate) fn sales_return_handle_not_found() -> Error {
    Error::NotFound("销售退货处理单不存在".into())
}
