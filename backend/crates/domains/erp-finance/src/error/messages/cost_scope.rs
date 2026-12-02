use crate::Error;

pub(crate) fn amount_limit_out_of_range() -> Error {
    Error::ValidationError("成本份额合计超出金额上限".into())
}
