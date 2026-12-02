//! 带参数的错误文案。

mod inventory;
mod scope;

pub(crate) use inventory::format_message as inventory;
pub(crate) use scope::format_message as scope;
