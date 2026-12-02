//! 带参数的错误文案。

mod approval;
mod document_registry;
mod work_item;

pub(crate) use approval::format_message as approval;
pub(crate) use document_registry::format_message as document_registry;
pub(crate) use work_item::format_message as work_item;
