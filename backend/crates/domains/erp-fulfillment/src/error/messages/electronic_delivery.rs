use crate::Error;

pub(crate) fn record_not_found() -> Error {
    Error::NotFound(ELECTRONIC_DELIVERY_NOT_FOUND.into())
}

pub(crate) const DELIVERY_FINGERPRINT_TOO_LONG: &str = "交付对象校验信息过长，请刷新后重试";

pub(crate) const ELECTRONIC_DELIVERY_NOT_FOUND: &str = "电子交付记录不存在";

pub(crate) const DELIVERY_FINGERPRINT_REQUIRED: &str = "缺少交付对象校验信息，请刷新后重试";
