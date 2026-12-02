//! 带参数的错误文案。

mod supplier_after_sales;
mod supplier_api_orders;
mod supplier_messages;

pub(crate) use supplier_after_sales::format_message as supplier_after_sales;
pub(crate) use supplier_api_orders::format_message as supplier_api_orders;
pub(crate) use supplier_messages::format_message as supplier_messages;
