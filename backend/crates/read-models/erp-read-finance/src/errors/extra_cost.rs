use crate::Error;

pub(crate) fn sales_fee_order_not_visible() -> Error {
    Error::NotFound("销售单不存在或无权查看附加费用".into())
}
