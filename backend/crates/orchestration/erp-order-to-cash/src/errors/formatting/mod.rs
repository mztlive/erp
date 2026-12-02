//! 带参数的错误文案。

mod order_to_cash;
mod sales_change;
mod sales_inquiry;

pub(crate) use order_to_cash::format_message as order_to_cash;
pub(crate) use sales_change::format_message as sales_change;
pub(crate) use sales_inquiry::format_message as sales_inquiry;
