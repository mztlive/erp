use std::fmt;

use erp_core::AccountKind;
use serde::{Deserialize, Serialize};
use validator::{Validate, ValidationError};

use crate::error::messages::auth::{CURRENT_PASSWORD_LENGTH_INVALID, NEW_PASSWORD_LENGTH_INVALID};

/// 接收后台登录凭证；身份类型参数不能切换到供应商门户认证。
#[derive(Debug, Deserialize, Validate)]
pub struct AuthRequest {
    /// 待验证的登录账号，长度为 3 至 32 个字符。
    #[validate(length(min = 3, max = 32, message = "账号长度须为 3 至 32 个字符"))]
    pub account: String,
    /// 待验证的密码，长度为 6 至 32 个字符。
    #[validate(length(min = 6, max = 32, message = "密码长度须为 6 至 32 个字符"))]
    pub password: String,
    /// 请求声明的账号类型；后台认证仅接受 `Admin`。
    pub account_kind: AccountKind,
}

/// 后台登录成功后返回给客户端的会话信息。
#[derive(Debug, Serialize, Deserialize)]
pub struct AuthResponse {
    /// 后续受保护请求使用的 JWT。
    pub token: String,
}

/// 后台已登录用户自助修改自己密码的请求。
#[derive(Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordRequest {
    /// 用于确认当前会话持有人的原密码，保留首尾空白，长度为 6 至 32 个字符。
    #[validate(custom(function = "validate_old_password"))]
    pub old_password: String,
    /// 待更换的新密码，保留首尾空白，长度为 6 至 32 个字符。
    #[validate(custom(function = "validate_new_password"))]
    pub new_password: String,
}

impl fmt::Debug for ChangePasswordRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ChangePasswordRequest")
            .field("old_password", &"[REDACTED]")
            .field("new_password", &"[REDACTED]")
            .finish()
    }
}

fn validate_old_password(password: &str) -> std::result::Result<(), ValidationError> {
    validate_password_length(password, CURRENT_PASSWORD_LENGTH_INVALID)
}

fn validate_new_password(password: &str) -> std::result::Result<(), ValidationError> {
    validate_password_length(password, NEW_PASSWORD_LENGTH_INVALID)
}

fn validate_password_length(
    password: &str,
    message: &'static str,
) -> std::result::Result<(), ValidationError> {
    if (6..=32).contains(&password.chars().count()) {
        return Ok(());
    }
    Err(ValidationError::new("length").with_message(message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    // 验证后台登录参数拒绝超出长度上限的账号和密码。
    #[test]
    fn backoffice_auth_request_rejects_unbounded_credentials() {
        let request = AuthRequest {
            account: "x".repeat(33),
            password: "x".repeat(33),
            account_kind: AccountKind::Admin,
        };
        assert!(request.validate().is_err());
    }

    #[test]
    fn change_password_request_enforces_character_bounds_and_preserves_spaces() {
        for (len, valid) in [(5, false), (6, true), (32, true), (33, false)] {
            for ch in ['a', '密'] {
                let value = ch.to_string().repeat(len);
                let ok_old =
                    ChangePasswordRequest { old_password: value.clone(), new_password: "password1".into() };
                let ok_new = ChangePasswordRequest { old_password: "password1".into(), new_password: value };
                assert_eq!(ok_old.validate().is_ok(), valid);
                assert_eq!(ok_new.validate().is_ok(), valid);
            }
        }
        let with_spaces =
            ChangePasswordRequest { old_password: " 12345".into(), new_password: "67890 ".into() };
        assert!(with_spaces.validate().is_ok());
    }

    #[test]
    fn change_password_request_rejects_unknown_fields_and_redacts_debug() {
        for payload in [
            r#"{"old_password":"password1","new_password":"password2","account_id":"other"}"#,
            r#"{"old_password":"password1","new_password":"password2","user_id":"other"}"#,
            r#"{"old_password":"password1","new_password":"password2","account":"other"}"#,
            r#"{"old_password":"password1","new_password":"password2","account_kind":"admin"}"#,
            r#"{"old_password":"password1","new_password":"password2","role_ids":["role-root"]}"#,
        ] {
            assert!(serde_json::from_str::<ChangePasswordRequest>(payload).is_err());
        }

        let req = ChangePasswordRequest {
            old_password: "secret-old-password".into(),
            new_password: "secret-new-password".into(),
        };
        let debug = format!("{req:?}");
        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("secret-old-password"));
        assert!(!debug.contains("secret-new-password"));
    }
}
