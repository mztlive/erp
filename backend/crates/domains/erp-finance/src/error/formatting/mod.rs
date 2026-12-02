//! 带参数的错误文案。

mod cost;
mod payable;
mod receivable;
mod shared;

pub(crate) use cost::format_message as cost;
pub(crate) use payable::format_message as payable;
pub(crate) use receivable::format_message as receivable;
pub(crate) use shared::format_message as shared;
