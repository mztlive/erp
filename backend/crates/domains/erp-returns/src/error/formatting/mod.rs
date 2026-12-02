//! 带参数的错误文案。

mod approval;
mod returns;

pub(crate) use approval::format_message as approval;
pub(crate) use returns::format_message as returns;
