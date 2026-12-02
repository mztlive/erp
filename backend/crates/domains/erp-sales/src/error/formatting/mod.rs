//! 带参数的错误文案。

mod sales_inquiry;
mod sales_inquiry_import;
mod sales_order;
mod sales_review;
mod sales_selection;

pub(crate) use sales_inquiry::format_message as sales_inquiry;
pub(crate) use sales_inquiry_import::format_message as sales_inquiry_import;
pub(crate) use sales_order::format_message as sales_order;
pub(crate) use sales_review::format_message as sales_review;
pub(crate) use sales_selection::format_message as sales_selection;
