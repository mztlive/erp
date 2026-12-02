//! 按业务能力管理的错误文案。

pub(crate) mod audit_log {
    pub(crate) const ACTOR_INVALID: &str = "操作人ID长度不符合要求";
    pub(crate) const ACTOR_REQUIRED: &str = "操作人ID不能为空";
    pub(crate) const AUDIT_LOG_NORMALIZE_REQUIRED_TEXT: &str = "动作长度不符合要求";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "动作不能为空";
    pub(crate) const NORMALIZED_ACTOR_IDENTITY_ACTOR_INVALID: &str = "操作人账号长度不符合要求";
    pub(crate) const NORMALIZED_ACTOR_IDENTITY_ACTOR_REQUIRED: &str = "操作人账号不能为空";
    pub(crate) const OBJECT_NUMBER_REQUIRED: &str = "业务对象编号不能为空，请检查后重试";
    pub(crate) const RECORD_MISSING: &str = "缺少本次操作的审计记录，请联系管理员";
    pub(crate) const RESOURCE_INVALID: &str = "资源类型长度不符合要求";
    pub(crate) const RESOURCE_REQUIRED: &str = "资源类型不能为空";
    pub(crate) const WITH_EVENT_SEQUENCE_INVALID: &str = "审计事件序号必须为正整数";
}

pub(crate) mod business_event {
    pub(crate) const CODE_LEN_BYTES_INVALID: &str = "审计稳定代码格式不符合要求";
    pub(crate) const FIELD_DUPLICATE: &str = "审计字段代码重复";
    pub(crate) const FIELD_INVALID: &str = "业务字段未登记在审计白名单中";
    pub(crate) const FIELD_STATUS_INVALID: &str = "审计字段值不符合登记的安全类型或状态白名单";
    pub(crate) const FIELD_UNSUPPORTED: &str = "审计字段包含不支持的特殊字符，请修改后重试";
    pub(crate) const LABEL_TRIM_CHARS_INVALID: &str = "审计中文标签不符合要求";
    pub(crate) const OBJECT_NUMBER_INVALID: &str = "业务对象编号长度不符合要求";
    pub(crate) const OBJECT_NUMBER_REQUIRED: &str = "业务对象编号不能为空，请检查后重试";
    pub(crate) const RECORD_FIELD_DUPLICATE: &str = "审计记录字段重复";
    pub(crate) const RECORD_FIELD_LIMIT_EXCEEDED: &str = "审计记录字段数量超过上限";
    pub(crate) const RESOURCE_INVALID: &str = "审计资源类型长度不符合要求";
    pub(crate) const REVISION_FIELD_INVALID: &str = "动作版本或审计字段数量不符合要求";
    pub(crate) const STATUS_DUPLICATE: &str = "审计状态代码重复";
    pub(crate) const STATUS_QUANTITY_INVALID: &str = "审计状态枚举数量不符合要求";
    pub(crate) const VALIDATE_PLAIN_TEXT_FIELD_UNSUPPORTED: &str =
        "审计字段包含不支持的特殊字符，请修改后重试";
    pub(crate) const WITH_EVENT_SEQUENCE_INVALID: &str = "审计事件序号必须为正整数";
}

pub(crate) mod catalog {
    use crate::Error;

    pub(crate) fn configuration_record_not_configured() -> Error {
        Error::ValidationError("此业务操作尚未配置审计记录，请联系管理员".into())
    }
}

pub(crate) mod execution {
    pub(crate) const RESULT_RECORD_MISMATCH: &str = "操作结果与审计记录不一致，请联系管理员";
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn prepare_business_log_invalid() -> Error {
        Error::ValidationError("业务审计目标不能为空".into())
    }

    pub(crate) fn record_mismatch() -> Error {
        Error::ValidationError("审计记录与本次操作不一致，请联系管理员".into())
    }
}
