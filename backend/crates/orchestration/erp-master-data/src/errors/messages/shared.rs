use crate::Error;

pub(crate) fn account_not_found() -> Error {
    Error::NotFound("银行账户不存在".into())
}

pub(crate) fn address_not_found() -> Error {
    Error::NotFound("地址不存在".into())
}

pub(crate) fn contact_not_found() -> Error {
    Error::NotFound("联系人不存在".into())
}

pub(crate) fn customer_not_found() -> Error {
    Error::NotFound("客户不存在".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商不存在".into())
}

pub(crate) fn system_time_invalid() -> Error {
    Error::Internal("系统时间非法".into())
}
