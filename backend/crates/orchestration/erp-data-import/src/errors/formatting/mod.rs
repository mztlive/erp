//! 带参数的错误文案。

mod contract_import;
mod data_transfer;
mod import_apply;
mod product_import;
mod sales_inquiry_import;

pub(crate) use contract_import::format_message as contract_import;
pub(crate) use data_transfer::format_message as data_transfer;
pub(crate) use import_apply::format_message as import_apply;
pub(crate) use product_import::format_message as product_import;
pub(crate) use sales_inquiry_import::format_message as sales_inquiry_import;
