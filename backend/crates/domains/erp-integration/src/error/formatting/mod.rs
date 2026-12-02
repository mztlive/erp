//! 带参数的错误文案。

mod scope;
mod shared;
mod task_decision;

pub(crate) use scope::format_message as scope;
pub(crate) use shared::format_message as shared;
pub(crate) use task_decision::format_message as task_decision;
