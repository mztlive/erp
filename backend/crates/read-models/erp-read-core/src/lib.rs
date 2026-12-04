//! 跨域读模型共用的错误、分页及订单行数量合同。

pub mod errors;
pub mod ports;
pub mod support;

pub use errors::returns::purchase_return_total_overflow;
pub use errors::{Error, Result};
pub use support::{
    OrderLineReturnQuantityView, dedup_ordered, dedup_sorted, dedup_trimmed_nonempty, ensure_deep_page,
};
