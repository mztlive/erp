//! 带参数的错误文案。

mod customer_profile;
mod offering_handover;
mod product_handover;
mod supplier_profile;

pub(crate) use customer_profile::format_message as customer_profile;
pub(crate) use offering_handover::format_message as offering_handover;
pub(crate) use product_handover::format_message as product_handover;
pub(crate) use supplier_profile::format_message as supplier_profile;
