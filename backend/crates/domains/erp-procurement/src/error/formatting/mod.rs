//! 带参数的错误文案。

mod procurement_responsibility;
mod purchase_order;

pub(crate) use procurement_responsibility::format_message as procurement_responsibility;
pub(crate) use purchase_order::format_message as purchase_order;
