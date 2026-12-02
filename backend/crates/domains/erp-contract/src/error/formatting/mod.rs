//! 带参数的错误文案。

mod contract;
mod recognition;
mod template;

pub(crate) use contract::format_message as contract;
pub(crate) use recognition::format_message as recognition;
pub(crate) use template::format_message as template;
