//! 带参数的错误文案。

mod authorization;
mod catalog;
mod portal;

pub(crate) use authorization::format_message as authorization;
pub(crate) use catalog::format_message as catalog;
pub(crate) use portal::format_message as portal;
