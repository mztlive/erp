use std::num::NonZeroU32;

use application_core::AuditActor;
use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{AccountKind, Result};
use serde::{Deserialize, Serialize};

use super::business_event::BusinessAuditEvent;
use crate::error::{Error as AuditError, Result as AuditResult};

/// 操作人ID最大长度。
pub(crate) const ACTOR_ID_MAX_LEN: usize = 128;
/// 操作人账号最大长度。
pub(crate) const ACTOR_ACCOUNT_MAX_LEN: usize = 64;
/// 审计动作最大长度。
const ACTION_MAX_LEN: usize = 128;
/// 资源类型最大长度。
pub(crate) const RESOURCE_TYPE_MAX_LEN: usize = 64;
/// 资源ID最大长度。
pub(crate) const RESOURCE_ID_MAX_LEN: usize = 64;
/// 消息最大长度。
const MESSAGE_MAX_LEN: usize = 8192;
/// 快照最大长度。
pub(crate) const SNAPSHOT_MAX_LEN: usize = 128;

/// 审计日志创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuditLogData {
    pub actor_id: String,
    pub actor_account: String,
    pub actor_type: AccountKind,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub success: bool,
    pub message: Option<String>,
}

/// 审计日志实体。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct AuditLog {
    #[serde(flatten)]
    pub base: BaseModel,
    pub actor_id: String,
    pub actor_account: String,
    pub actor_type: AccountKind,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub success: bool,
    pub message: Option<String>,
    /// 类型化业务事件；历史日志缺失时保持缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_event: Option<BusinessAuditEvent>,
}

impl AuditLog {
    /// 给同一命令的结构化日志补上从 `1` 开始的写入序号，供还原批次顺序；不改变事件身份、时间或摘要。序号为零或日志没有结构化事件时返回 `Error::ValidationError`。
    pub fn with_event_sequence(mut self, sequence: u32) -> AuditResult<Self> {
        let sequence = NonZeroU32::new(sequence).ok_or_else(|| {
            AuditError::ValidationError(crate::error::messages::audit_log::WITH_EVENT_SEQUENCE_INVALID.into())
        })?;
        structured_event_mut(&mut self)?.event_sequence = sequence;
        Ok(self)
    }

    /// 沿用入口捕获的请求号关联调用链；内部命令、空白值或没有请求时保持缺失，不改事件身份、时间或摘要。编号超长返回 `Error::Logic`；缺少结构化事件或编号含控制字符返回 `Error::ValidationError`。
    pub fn with_request_id(self, request_id: Option<String>) -> AuditResult<Self> {
        self.update_snapshot(request_id, "请求编号", false, |event, value| {
            event.request_id = value;
        })
    }

    /// 写入认证时取得的操作人名称，并按快照刷新摘要，避免展示历史日志时查当前账号回填；未知或空白保持缺失。名称超长返回 `Error::Logic`；缺少结构化事件或名称含控制字符返回 `Error::ValidationError`。
    pub fn with_actor_name_snapshot(self, name: Option<String>) -> AuditResult<Self> {
        self.update_snapshot(name, "操作人名称", true, |event, value| {
            event.actor_name_snapshot = value;
        })
    }

    /// 写入服务端稳定命令号以关联回执，不把幂等键或指纹写进展示事件；空白保持缺失，日志身份、时间和摘要不变。编号超长返回 `Error::Logic`；缺少结构化事件或编号含控制字符返回 `Error::ValidationError`。
    pub fn with_command_id(self, command_id: Option<String>) -> AuditResult<Self> {
        self.update_snapshot(command_id, "命令编号", false, |event, value| {
            event.command_id = value;
        })
    }

    /// 冻结事件发生时已知的业务编号并刷新摘要，不查询当前对象补齐；未知或空白保持缺失。编号超长返回 `Error::Logic`；缺少结构化事件或编号含控制字符返回 `Error::ValidationError`。
    pub fn with_resource_number(self, number: Option<String>) -> AuditResult<Self> {
        self.update_snapshot(number, "业务编号", true, |event, value| {
            event.resource_number_snapshot = value;
        })
    }

    fn update_snapshot(
        mut self,
        value: Option<String>,
        field: &str,
        refresh_message: bool,
        assign: impl FnOnce(&mut BusinessAuditEvent, Option<String>),
    ) -> AuditResult<Self> {
        let value = normalized_snapshot(value, field)?;
        let event = structured_event_mut(&mut self)?;
        assign(event, value);
        if refresh_message {
            self.message = Some(event.message());
        }
        Ok(self)
    }

    /// 从已鉴权操作人提取 ID、账号和类型，准备成功资源日志的原始数据；不保留操作人名称或请求号，不验证动作登记，说明原样带入。资源 ID 去空白后为空时返回 `Error::ValidationError`，否则按原文保存为 `Some`。
    pub fn success_resource_data(
        actor: AuditActor,
        action: &str,
        resource_type: &str,
        resource_id: String,
        message: Option<String>,
    ) -> AuditResult<AuditLogData> {
        if resource_id.trim().is_empty() {
            return Err(AuditError::ValidationError(
                crate::error::messages::audit_log::OBJECT_NUMBER_REQUIRED.to_string(),
            ));
        }
        let (actor_id, actor_account, actor_type) = actor.into_parts();
        Ok(AuditLogData {
            actor_id,
            actor_account,
            actor_type,
            action: action.to_string(),
            resource_type: resource_type.to_string(),
            resource_id: Some(resource_id),
            success: true,
            message,
        })
    }

    /// 用给定 ID 建立尚无结构化事件的审计日志，供内部日志写入或后续事件封装。必填文本去首尾空白，可选空白转为缺失；ID 原样写入 `BaseModel`。
    /// 必填项为空或任一受限字段超长时返回 `erp_core::Error::LogicError`。操作人 ID、账号、动作、资源类型、资源 ID 和消息的字符上限依次为 128、64、128、64、64、8192。
    pub fn new(id: String, data: AuditLogData) -> Result<Self> {
        let (actor_id, actor_account) = normalized_actor_identity(data.actor_id, data.actor_account)?;
        let action = normalize_required_text(
            data.action,
            crate::error::messages::audit_log::NEW_NORMALIZE_REQUIRED_TEXT,
            ACTION_MAX_LEN,
            crate::error::messages::audit_log::AUDIT_LOG_NORMALIZE_REQUIRED_TEXT,
        )?;
        let resource_type = normalize_required_text(
            data.resource_type,
            crate::error::messages::audit_log::RESOURCE_REQUIRED,
            RESOURCE_TYPE_MAX_LEN,
            crate::error::messages::audit_log::RESOURCE_INVALID,
        )?;
        let resource_id = normalize_optional_text(data.resource_id, "业务对象编号", RESOURCE_ID_MAX_LEN)?;
        let message = normalize_optional_text(data.message, "消息", MESSAGE_MAX_LEN)?;

        Ok(Self {
            base: BaseModel::new(id),
            actor_id,
            actor_account,
            actor_type: data.actor_type,
            action,
            resource_type,
            resource_id,
            success: data.success,
            message,
            structured_event: None,
        })
    }
}

pub(super) fn normalized_actor_identity(id: String, account: String) -> Result<(String, String)> {
    let id = normalize_required_text(
        id,
        crate::error::messages::audit_log::ACTOR_REQUIRED,
        ACTOR_ID_MAX_LEN,
        crate::error::messages::audit_log::ACTOR_INVALID,
    )?;
    let account = normalize_required_text(
        account,
        crate::error::messages::audit_log::NORMALIZED_ACTOR_IDENTITY_ACTOR_REQUIRED,
        ACTOR_ACCOUNT_MAX_LEN,
        crate::error::messages::audit_log::NORMALIZED_ACTOR_IDENTITY_ACTOR_INVALID,
    )?;
    Ok((id, account))
}

pub(crate) fn normalized_snapshot_with_message(
    value: Option<String>,
    field: &str,
    control_error: &str,
) -> AuditResult<Option<String>> {
    let value = normalize_optional_text(value, field, SNAPSHOT_MAX_LEN)?;
    if value.as_ref().is_some_and(|value| value.chars().any(char::is_control)) {
        return Err(AuditError::ValidationError(control_error.to_string()));
    }
    Ok(value)
}

fn normalized_snapshot(value: Option<String>, field: &str) -> AuditResult<Option<String>> {
    normalized_snapshot_with_message(
        value,
        field,
        &crate::error::formatting::audit_log!(
            normalized_snapshot_normalized_snapshot_with_message,
            field = field
        ),
    )
}

fn structured_event_mut(log: &mut AuditLog) -> AuditResult<&mut BusinessAuditEvent> {
    log.structured_event
        .as_mut()
        .ok_or_else(|| AuditError::ValidationError(crate::error::messages::audit_log::RECORD_MISSING.into()))
}

#[cfg(test)]
mod tests {
    use application_core::AuditActor;
    use erp_core::{AccountKind, Error as CoreError};
    use serde_json::Value;

    use super::{AuditError, AuditLog, AuditLogData, AuditResult};
    use crate::{AuditActorLogs, AuditAttemptResult, BusinessEventContext, registered_action};

    type SnapshotSetter = fn(AuditLog, Option<String>) -> AuditResult<AuditLog>;

    const SNAPSHOT_SETTERS: &[(SnapshotSetter, &str, &str)] = &[
        (AuditLog::with_request_id, "request_id", "请求编号"),
        (AuditLog::with_actor_name_snapshot, "actor_name_snapshot", "操作人名称"),
        (AuditLog::with_command_id, "command_id", "命令编号"),
        (AuditLog::with_resource_number, "resource_number_snapshot", "业务编号"),
    ];

    fn audit_actor() -> AuditActor {
        AuditActor::new("admin-1".to_string(), "root".to_string(), AccountKind::Admin)
    }

    fn audit_data() -> AuditLogData {
        AuditLogData {
            actor_id: "actor-1".to_string(),
            actor_account: "admin01".to_string(),
            actor_type: AccountKind::Admin,
            action: "auth.login".to_string(),
            resource_type: "auth".to_string(),
            resource_id: None,
            success: true,
            message: None,
        }
    }

    #[test]
    fn new_should_keep_audit_fields() {
        let log = AuditLog::new("audit-1".to_string(), audit_data()).unwrap();
        assert_eq!(log.actor_id, "actor-1");
        assert_eq!(log.action, "auth.login");
    }

    #[test]
    fn new_should_reject_unbounded_actor_identity() {
        let mut data = audit_data();
        data.actor_account = "x".repeat(65);

        assert!(AuditLog::new("audit-1".to_string(), data).is_err());
    }

    #[test]
    fn actor_identity_normalization_keeps_unicode_limits_in_logs_and_contexts() {
        for (id, account) in [("人".to_string(), "号".to_string()), ("人".repeat(128), "号".repeat(64))] {
            for kind in [AccountKind::Admin, AccountKind::Supplier] {
                let mut data = audit_data();
                data.actor_id = format!("\u{3000}\t{id}\n ");
                data.actor_account = format!(" \n{account}\t\u{3000}");
                data.actor_type = kind;
                let actor = AuditActor::new(data.actor_id.clone(), data.actor_account.clone(), kind);
                let log = AuditLog::new("audit-1".into(), data).unwrap();
                let context =
                    BusinessEventContext::new(actor, registered_action("auth.login", "auth").unwrap())
                        .unwrap();
                let attempt = context.attempt(AuditAttemptResult::Rejected);
                assert_eq!(log.actor_id, id);
                assert_eq!(log.actor_account, account);
                assert_eq!(log.actor_type, kind);
                assert_eq!(attempt.actor_id, id);
                assert_eq!(attempt.actor_account, account);
                assert_eq!(attempt.actor_type, kind);
                assert!(log.structured_event.is_none());
            }
        }
    }

    #[test]
    fn actor_identity_errors_keep_id_then_account_priority_in_both_constructors() {
        for (id, account, expected) in [
            (String::new(), "账".repeat(65), "操作人ID不能为空"),
            ("\u{3000}\t\n ".into(), String::new(), "操作人ID不能为空"),
            ("人".repeat(129), String::new(), "操作人ID长度不符合要求"),
            ("valid".into(), "\u{3000}\t\n ".into(), "操作人账号不能为空"),
            ("valid".into(), "账".repeat(65), "操作人账号长度不符合要求"),
            ("人\0员".into(), "账".repeat(65), "操作人账号长度不符合要求"),
        ] {
            let actor = AuditActor::new(id.clone(), account.clone(), AccountKind::Admin);
            let mut data = audit_data();
            data.actor_id = id;
            data.actor_account = account;
            data.action = " ".into();
            assert!(matches!(
                AuditLog::new("audit-1".into(), data),
                Err(CoreError::LogicError(message)) if message == expected
            ));
            assert!(matches!(
                BusinessEventContext::new(actor, registered_action("auth.login", "auth").unwrap()),
                Err(AuditError::Logic(CoreError::LogicError(message))) if message == expected
            ));
        }
    }

    #[test]
    fn actor_control_character_validation_remains_specific_to_business_contexts() {
        for (id, account) in [("人\0员", "account"), ("actor", "账\n号")] {
            let mut data = audit_data();
            data.actor_id = id.into();
            data.actor_account = account.into();
            let log = AuditLog::new("audit-1".into(), data).unwrap();
            assert_eq!(log.actor_id, id);
            assert_eq!(log.actor_account, account);
            let actor = AuditActor::new(id.into(), account.into(), AccountKind::Admin);
            assert!(matches!(
                BusinessEventContext::new(actor, registered_action("auth.login", "auth").unwrap()),
                Err(AuditError::ValidationError(message)) if message == "审计字段包含不支持的特殊字符，请修改后重试"
            ));
        }
    }

    #[test]
    fn success_resource_data_rejects_blank_resource_id() {
        let result = AuditLog::success_resource_data(
            audit_actor(),
            "customer.create",
            "customer",
            "  ".to_string(),
            None,
        );

        assert!(result.is_err());
    }

    #[test]
    fn actor_name_snapshot_keeps_event_identity_and_safe_chinese_message() {
        let log = audit_actor()
            .resource_log_with_message(
                "customer.create",
                "customer",
                "customer-1".to_string(),
                Some("password=private-body".to_string()),
            )
            .unwrap();
        let base = log.base.clone();
        let restored = log.with_actor_name_snapshot(Some("  周晓彤  ".to_string())).unwrap();

        assert_eq!(restored.base, base);
        assert_eq!(
            restored.structured_event.as_ref().unwrap().actor_name_snapshot.as_deref(),
            Some("周晓彤")
        );
        assert!(restored.message.as_ref().unwrap().contains("周晓彤"));
        assert!(restored.message.as_ref().unwrap().contains("创建客户"));
        assert!(!serde_json::to_string(&restored).unwrap().contains("private-body"));
    }

    #[test]
    fn request_and_sequence_setters_preserve_identity_and_safe_projection() {
        let log = audit_actor()
            .resource_log("customer.create", "customer", "customer-1".into())
            .unwrap()
            .with_actor_name_snapshot(Some("周晓彤".into()))
            .unwrap()
            .with_command_id(Some("command-1".into()))
            .unwrap();
        let base = log.base.clone();
        let message = log.message.clone();
        let log = log.with_request_id(Some("  trace-1  ".into())).unwrap().with_event_sequence(7).unwrap();
        let event = log.structured_event.as_ref().unwrap();
        assert_eq!(log.base, base);
        assert_eq!(log.message, message);
        assert_eq!(event.event_sequence.get(), 7);
        assert_eq!(event.request_id.as_deref(), Some("trace-1"));
        assert_eq!(event.actor_name_snapshot.as_deref(), Some("周晓彤"));
        assert_eq!(event.command_id.as_deref(), Some("command-1"));

        let internal = log.with_request_id(None).unwrap();
        assert!(internal.structured_event.unwrap().request_id.is_none());
    }

    #[test]
    fn request_and_sequence_setters_reject_unsafe_or_unstructured_values() {
        let log = audit_actor().resource_log("customer.create", "customer", "customer-1".into()).unwrap();
        assert!(log.clone().with_event_sequence(0).is_err());
        assert!(log.clone().with_request_id(Some("x".repeat(129))).is_err());
        assert!(log.with_request_id(Some("trace\nsecret".into())).is_err());

        let raw = AuditLog::new("audit-1".into(), audit_data()).unwrap();
        assert!(raw.clone().with_event_sequence(1).is_err());
        assert!(raw.with_request_id(Some("trace-1".into())).is_err());
    }

    #[test]
    fn actor_name_snapshot_keeps_missing_name_and_rejects_unsafe_input() {
        let log =
            audit_actor().resource_log("customer.create", "customer", "customer-1".to_string()).unwrap();
        let unknown = log.clone().with_actor_name_snapshot(None).unwrap();

        assert_eq!(unknown.structured_event.as_ref().unwrap().actor_name_snapshot, None);

        assert!(log.clone().with_actor_name_snapshot(Some("x".repeat(129))).is_err());
        assert!(log.with_actor_name_snapshot(Some("name\nsecret".to_string())).is_err());
        assert!(
            AuditLog::new("audit-1".to_string(), audit_data())
                .unwrap()
                .with_actor_name_snapshot(Some("周晓彤".to_string()))
                .is_err()
        );
    }

    #[test]
    fn snapshot_setters_normalize_unicode_limits_and_clear_unknown_values() {
        let log = audit_actor()
            .resource_log("customer.create", "customer", "customer-1".into())
            .unwrap()
            .with_request_id(Some("request-original".into()))
            .unwrap()
            .with_command_id(Some("command-original".into()))
            .unwrap()
            .with_actor_name_snapshot(Some("发生时名称".into()))
            .unwrap()
            .with_resource_number(Some("KH-original".into()))
            .unwrap();
        let limit = "名".repeat(128);
        for &(setter, key, _) in SNAPSHOT_SETTERS {
            for (input, expected) in [
                (None, None),
                (Some(String::new()), None),
                (Some(" \t\n ".into()), None),
                (Some("  名称  ".into()), Some("名称".to_string())),
                (Some(format!(" \t{limit}\n ")), Some(limit.clone())),
            ] {
                let updated = setter(log.clone(), input).unwrap();
                let mut event = serde_json::to_value(log.structured_event.as_ref().unwrap()).unwrap();
                if let Some(value) = expected {
                    event[key] = Value::String(value);
                } else {
                    event.as_object_mut().unwrap().remove(key);
                }
                let mut expected = log.clone();
                expected.structured_event = Some(serde_json::from_value(event).unwrap());
                if matches!(key, "actor_name_snapshot" | "resource_number_snapshot") {
                    expected.message = Some(expected.structured_event.as_ref().unwrap().message());
                }
                assert_eq!(updated, expected);
            }
        }
    }

    #[test]
    fn snapshot_setters_keep_input_errors_before_missing_event() {
        let structured =
            audit_actor().resource_log("customer.create", "customer", "customer-1".into()).unwrap();
        let raw = AuditLog::new("audit-1".into(), audit_data()).unwrap();
        for &(setter, _, field) in SNAPSHOT_SETTERS {
            for log in [&structured, &raw] {
                for value in ["名".repeat(129), format!("{}\n末", "名".repeat(128))] {
                    assert!(matches!(
                        setter(log.clone(), Some(value)),
                        Err(AuditError::Logic(CoreError::LogicError(message)))
                            if message == format!("{field}长度不符合要求")
                    ));
                }

                for value in ["名\n称", "名\0称", "名\u{7f}称"] {
                    assert!(matches!(
                        setter(log.clone(), Some(value.into())),
                        Err(AuditError::ValidationError(message))
                            if message == format!("{field}包含非法字符")
                    ));
                }
            }

            for value in [None, Some(String::new()), Some(" \t\n ".into()), Some("valid".into())] {
                assert!(matches!(
                    setter(raw.clone(), value),
                    Err(AuditError::ValidationError(message)) if message == "缺少本次操作的审计记录，请联系管理员"
                ));
            }
        }
    }

    #[test]
    fn event_sequence_keeps_positive_limit_and_missing_event_error_order() {
        let log = audit_actor().resource_log("customer.create", "customer", "customer-1".into()).unwrap();
        let updated = log.clone().with_event_sequence(u32::MAX).unwrap();
        assert_eq!(updated.base, log.base);
        assert_eq!(updated.message, log.message);
        assert_eq!(updated.structured_event.unwrap().event_sequence.get(), u32::MAX);

        let raw = AuditLog::new("audit-1".into(), audit_data()).unwrap();
        assert!(matches!(
            raw.clone().with_event_sequence(0),
            Err(AuditError::ValidationError(message)) if message == "审计事件序号必须为正整数"
        ));
        assert!(matches!(
            raw.with_event_sequence(u32::MAX),
            Err(AuditError::ValidationError(message)) if message == "缺少本次操作的审计记录，请联系管理员"
        ));
    }
}
