//! 按业务能力管理的错误文案。

pub(crate) mod authorization {
    pub(crate) const WAREHOUSE_QUERY_MISMATCH: &str = "仓库查询授权模型不匹配";
    pub(crate) const WAREHOUSE_SOURCE_INVALID: &str = "仓库身份没有来源关系";
    pub(crate) const WAREHOUSE_UNSUPPORTED: &str = "仓库身份仅支持仓库事实";
}

pub(crate) mod directory {
    use crate::Error;

    pub(crate) fn catalog_changed() -> Error {
        Error::ConflictError("DATA_SCOPE_CHANGED：目录已变化，请重新查询".into())
    }

    pub(crate) fn scope_revision_required() -> Error {
        Error::ConflictError("DATA_SCOPE_CHANGED：后续页必须提供范围版本".into())
    }

    pub(crate) fn warehouse_limit_limit_exceeded() -> Error {
        Error::ValidationError("仓库总数超过上限".into())
    }

    pub(crate) fn warehouse_scope_changed() -> Error {
        Error::ConflictError("DATA_SCOPE_CHANGED：仓库范围已变化".into())
    }
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) fn handler_identity_failed() -> Error {
        Error::Internal("身份端口未接线".into())
    }

    pub(crate) fn object_required() -> Error {
        Error::ValidationError("操作对象标识不能为空".into())
    }

    pub(crate) fn persist_failed() -> Error {
        Error::Internal("审计端口未接线".into())
    }
}

pub(crate) mod warehouse {
    use crate::Error;

    pub(crate) const END_START_REQUIRED: &str = "生效结束日必须晚于生效开始日";
    pub(crate) const FULFILLMENT_HANDLER_WAREHOUSE_INVALID: &str = "目标仓库已停用，请先更换仓库";
    pub(crate) const KEY_ERROR: &str = "关键词命中修订过多，请使用更精确的关键词";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "敏感信息内容过长";
    pub(crate) const REASON_CHANGED: &str = "变更原因不能为空";
    pub(crate) const REASON_CHANGED_TOO_LONG: &str = "变更原因过长";
    pub(crate) const SKU_WAREHOUSE_DISALLOWED: &str = "同一仓库和SKU的启用区间不得重叠";
    pub(crate) const START_REQUIRED: &str = "修订序号必须从 1 开始";
    pub(crate) fn update_policy_not_found() -> Error {
        Error::NotFound("预警策略不存在".into())
    }

    pub(crate) const UPDATE_REVISION_CONFLICT: &str = "当前资料已有更新版本，请刷新核对后再试";
    pub(crate) const VALIDATION_FAILED: &str = "敏感信息校验失败，请稍后重试";
    pub(crate) const VALUE_TO_DECIMAL_IS_SIGN_NEGATIVE_INVALID: &str = "预警阈值不能为负数";
    pub(crate) const WAREHOUSE_INVALID: &str = "仓库修订不属于当前仓库";
    pub(crate) const WAREHOUSE_NAME_REQUIRED: &str = "仓库名称不能为空";
    pub(crate) const WAREHOUSE_NAME_TOO_LONG: &str = "仓库名称过长";
    pub(crate) fn warehouse_not_found() -> Error {
        Error::NotFound("仓库不存在".into())
    }

    pub(crate) const WAREHOUSE_REQUIRED: &str = "仓库代码不能为空";
    pub(crate) const WAREHOUSE_REVISION_NORMALIZE_REQUIRED_TEXT: &str = "敏感信息加密失败，请稍后重试";
    pub(crate) const WAREHOUSE_TOO_LONG: &str = "仓库代码过长";
    pub(crate) const WAREHOUSE_VALIDATION_FAILED: &str = "敏感信息校验失败，请稍后重试";
    pub(crate) const SENSITIVE_INFORMATION_VALIDATION_FAILED: &str = "敏感信息校验失败，请稍后重试";

    pub(crate) const INBOUND_HANDLER_UNCONFIGURED: &str = "目标仓库未配置入库经办人，请先完成仓库责任配置";
    pub(crate) const OUTBOUND_HANDLER_UNCONFIGURED: &str = "目标仓库未配置仓发经办人，请先完成仓库责任配置";
}
