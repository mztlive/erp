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

    pub(crate) fn customer_query_limit() -> Self {
        Self::ValidationError("客户查询超过上限，请收窄组织或负责人条件".into())
    }

    pub(crate) fn system_time_invalid() -> Self {
        Self::Internal("系统时间非法".into())
    }

    pub(crate) fn quality_current_group_invalid() -> Self {
        Self::ValidationError("经营分析仅支持按客户、当前负责人或当前负责组织分组，请重新选择".into())
    }

    pub(crate) fn quality_attribution_group_invalid() -> Self {
        Self::ValidationError("贡献分析仅支持按历史归属人员或组织分组，请重新选择".into())
    }

    pub(crate) fn quality_pagination_invalid() -> Self {
        Self::ValidationError("页码超出范围，或每页条数不是 20、50、100，请从第一页重新查询".into())
    }

    pub(crate) fn quality_scope_version_required() -> Self {
        Self::ValidationError("无法继续查看后续页，请从第一页刷新后再翻页".into())
    }

    pub(crate) fn quality_query_expired() -> Self {
        Self::ValidationError("当前查询已失效，请从第一页重新查询".into())
    }

    pub(crate) fn quality_sort_invalid() -> Self {
        Self::ValidationError("无法应用当前排序，请重新选择排序列和升降顺序".into())
    }

    pub(crate) fn quality_sort_unsupported() -> Self {
        Self::ValidationError("客户质量报表不支持当前排序方式，请选择报表中可排序的列".into())
    }

    pub(crate) fn quality_group_invalid(name: &str) -> Self {
        Self::ValidationError(format!("未选中有效的{name}，请返回报表重新选择分组"))
    }
}

pub(crate) fn customer_quality_relation_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知客户质量关系".into())
}

pub(crate) fn customer_quality_resource_mismatch() -> erp_identity::Error {
    erp_identity::Error::ValidationError("客户质量查询资源错配".into())
}

pub(crate) fn recent_customer_document_limit() -> persistence_core::Error {
    persistence_core::Error::EntityMetadataOutOfRange("customer_center_recent_limit")
}
