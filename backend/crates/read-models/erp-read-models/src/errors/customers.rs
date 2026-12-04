use super::Error;

impl Error {
    pub(crate) fn account_inactive() -> Self {
        Self::Forbidden("账号已失效".into())
    }

    pub(crate) fn customer_not_found() -> Self {
        Self::NotFound("客户不存在".into())
    }

    pub(crate) fn customer_party_not_found() -> Self {
        Self::NotFound("客户关联主体不存在".into())
    }

    pub(crate) fn system_time_invalid() -> Self {
        Self::Internal("系统时间非法".into())
    }
}

pub(crate) fn recent_customer_document_limit() -> persistence_core::Error {
    persistence_core::Error::EntityMetadataOutOfRange("customer_center_recent_limit")
}
