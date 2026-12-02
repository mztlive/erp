//! 带参数的错误文案。

mod delivery_template;
mod portal;
mod shared;
mod supplier_fulfillment;
mod supplier_offering;
mod supplier_settlement;

pub(crate) use delivery_template::format_message as delivery_template;
pub(crate) use portal::format_message as portal;
pub(crate) use shared::format_message as shared;
pub(crate) use supplier_fulfillment::format_message as supplier_fulfillment;
pub(crate) use supplier_offering::format_message as supplier_offering;
pub(crate) use supplier_settlement::format_message as supplier_settlement;
