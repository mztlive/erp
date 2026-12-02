//! 带参数的错误文案。

mod fulfillment_execution;
mod inventory_adjustment;
mod supply_execution;

pub(crate) use fulfillment_execution::format_message as fulfillment_execution;
pub(crate) use inventory_adjustment::format_message as inventory_adjustment;
pub(crate) use supply_execution::format_message as supply_execution;
