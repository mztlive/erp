//! 带参数的错误文案。

mod access_control;
mod authorization;
mod authorization_bundle;
mod iam;
mod organization;
mod portal;

pub(crate) use access_control::format_message as access_control;
pub(crate) use authorization::format_message as authorization;
pub(crate) use authorization_bundle::format_message as authorization_bundle;
pub(crate) use iam::format_message as iam;
pub(crate) use organization::format_message as organization;
pub(crate) use portal::format_message as portal;
