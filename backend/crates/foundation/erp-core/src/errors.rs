use erp_permissions::ParsePermissionError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    LogicError(String),

    /// 字段校验失败（结构化变体，逐步收敛字符串兜底；历史调用仍可用 `LogicError`）。
    #[error("字段校验失败：{field} {message}")]
    Validation { field: String, message: String },

    /// 状态迁移非法（数据模型第 7 章固定状态机，第 13 章禁止运行时扩展邻接矩阵）。
    #[error("非法状态迁移：{from} → {to}")]
    InvalidStateTransition { from: String, to: String },
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self::LogicError(message.to_string())
    }
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::LogicError(message)
    }
}

impl From<ParsePermissionError> for Error {
    // 公共权限解析失败进入 ERP 共享错误时，保留原文案以兼容业务值校验的错误处理。
    fn from(error: ParsePermissionError) -> Self {
        Self::LogicError(error.to_string())
    }
}

impl Error {
    /// 字段规则失败时构造带字段名及说明的错误，便于上层保留结构而非拼成单一文案。
    pub fn validation(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Validation { field: field.into(), message: message.into() }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn assignees_required() -> Self {
        Self::from("负责人池至少需要一名负责人")
    }

    pub(crate) fn assignee_count_out_of_range() -> Self {
        Self::from("负责人池人数必须在 1 至 100 之间")
    }

    pub(crate) fn duplicate_assignee() -> Self {
        Self::from("负责人池不能重复选择同一负责人")
    }

    pub(crate) fn invalid_dropship_region_rule() -> Self {
        Self::from("代发价已含运费，代发规则只能选择配送或不配送")
    }

    pub(crate) fn region_not_found() -> Self {
        Self::from("找不到该地区，请重新选择")
    }

    pub(crate) fn recipient_district_required() -> Self {
        Self::from("收货地区须选择到区县")
    }

    pub(crate) fn invalid_region() -> Self {
        Self::from("所选地区无效，请重新选择")
    }

    pub(crate) fn revision_overflow() -> Self {
        Self::from("修订序号已达上限")
    }

    pub(crate) fn invalid_date() -> Self {
        Self::from("请填写有效日期，例如 2026-08-05")
    }

    pub(crate) fn timestamp_out_of_range() -> Self {
        Self::from("Unix 时间戳超出可表示范围")
    }
}

impl Error {
    pub(crate) fn calendar_period_out_of_range() -> Self {
        Self::from("自然周期日期超出支持范围")
    }

    pub(crate) fn delivery_region_limit(mode: &str, maximum: usize) -> Self {
        Self::from(format!("{mode}规则最多 {maximum} 个地区"))
    }

    pub(crate) fn duplicate_delivery_region(mode: &str, region: impl std::fmt::Display) -> Self {
        Self::from(format!("{mode}规则中地区 {region} 重复"))
    }

    pub(crate) fn decimal_scale_exceeded(label: &str, scale: u32) -> Self {
        Self::from(format!("{label}最多保留 {scale} 位小数，请修改后重试"))
    }

    pub(crate) fn invalid_decimal(label: &str) -> Self {
        Self::from(format!("请填写有效的{label}"))
    }

    pub(crate) fn contact_too_long(message: &str, maximum: usize) -> Self {
        Self::from(format!("{message}，最多支持 {maximum} 个字符，请缩短后重试"))
    }
}

pub(crate) const EMPTY_ASSIGNEE: &str = "负责人不能为空";
pub(crate) const ASSIGNEE_TOO_LONG: &str = "负责人过长";

pub(crate) const DECIMAL128_BYTE_LENGTH: &str = "Decimal128 必须为 16 字节";

pub(crate) const EMAIL_TOO_LONG: &str = "邮箱长度过长";
pub(crate) const INVALID_EMAIL: &str = "邮箱格式不正确";
pub(crate) const PHONE_TOO_LONG: &str = "手机号长度过长";
pub(crate) const INVALID_PHONE: &str = "手机号格式不正确";

pub(crate) fn invalid_text_length(label: &str) -> String {
    format!("{label}长度不符合要求")
}

pub(crate) fn phone_validation_error() -> validator::ValidationError {
    validator::ValidationError::new("无效的手机号码格式")
}

pub(crate) fn email_validation_error() -> validator::ValidationError {
    validator::ValidationError::new("无效的邮箱格式")
}

pub(crate) fn decimal_requires_string<E: serde::de::Error>(value: f64) -> E {
    E::custom(format!("金额必须用字符串传输，不接受 JSON 浮点数 {value}，见 P0-4.1"))
}

pub(crate) fn unknown_decimal_extension<E: serde::de::Error>(key: &str) -> E {
    E::custom(format!("未知金额扩展键：{key}"))
}

pub(crate) fn decimal_value_missing<E: serde::de::Error>() -> E {
    E::custom("缺少金额值")
}

pub(crate) fn timestamp_out_of_i64_range<E: serde::de::Error>() -> E {
    E::custom("时间戳超出 i64 可表示范围")
}

// 为两条整数解码路径统一提示 P0-4.1 的字符串传输约束，并示例如何传该值。
pub(crate) fn json_integer_rejected<E: serde::de::Error>(value: impl std::fmt::Display) -> E {
    E::custom(format!("金额必须用字符串传输（如 \"{value}\"），见 P0-4.1，不接受 JSON 数字"))
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn string_conversions_should_preserve_error_text() {
        let borrowed = Error::from("业务错误");
        let owned = Error::from("业务错误".to_string());
        assert_eq!(borrowed.to_string(), "业务错误");
        assert_eq!(owned.to_string(), "业务错误");
    }
}

impl Error {
    pub(crate) fn invalid_frozen_file() -> Self {
        Self::from("审批材料元数据无效")
    }
}
