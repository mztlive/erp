//! 审批 outbox 的站内信投递与重试分类。
use async_trait::async_trait;
use erp_notification::{Channel, Error, NotificationData, NotificationService};
use erp_workflow::ApprovalNotificationOutbox;
use erp_workflow::entity::approval_integration::ApprovalNotificationEventKind;
use erp_workflow::service::approval::execution::notification_worker::{
    ApprovalNotificationDelivery, DeliveryAttempt,
};

pub struct ApprovalNotifications(NotificationService);

impl ApprovalNotifications {
    pub fn new(service: NotificationService) -> Self {
        Self(service)
    }
}

#[async_trait]
impl ApprovalNotificationDelivery for ApprovalNotifications {
    async fn deliver(&self, item: &ApprovalNotificationOutbox) -> DeliveryAttempt {
        for recipient in &item.recipient_user_ids {
            if let Err(error) = self.0.notify(message(item, recipient), &Channel::Inbox).await {
                return match error {
                    Error::Invalid(_) | Error::Conflict | Error::Rejected => DeliveryAttempt::Fatal,
                    _ => DeliveryAttempt::Retryable,
                };
            }
        }
        DeliveryAttempt::Delivered
    }
}

fn message(item: &ApprovalNotificationOutbox, recipient: &str) -> NotificationData {
    let params = &item.template_params;
    let label = event_label(item.event_kind);
    NotificationData {
        dedup_key: format!("approval:{}", item.dedup_key),
        recipient_id: recipient.to_owned(),
        title: label.to_owned(),
        body: format!(
            "{} {}：{}。当前环节：{}。",
            params.document_type_label, params.document_no, label, params.current_node_name
        ),
        // 旧 outbox 未保存可导航的实例 ID，统一进入本人队列，不从去重键猜测对象 ID。
        href: Some("/workspace/tasks".into()),
    }
}

fn event_label(event: ApprovalNotificationEventKind) -> &'static str {
    match event {
        ApprovalNotificationEventKind::Started => "审批已发起",
        ApprovalNotificationEventKind::Entered => "有新的待审批事项",
        ApprovalNotificationEventKind::NodeApproved => "审批环节已通过",
        ApprovalNotificationEventKind::NodeRejected => "审批已退回",
        ApprovalNotificationEventKind::Blocked => "审批需要处理",
        ApprovalNotificationEventKind::Resumed => "审批已恢复",
        ApprovalNotificationEventKind::Cancelled | ApprovalNotificationEventKind::BlockedCancelled => {
            "审批已取消"
        },
        ApprovalNotificationEventKind::Completed => "审批已通过",
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_workflow::entity::approval_integration::ApprovalNotificationTemplateParams;

    use super::*;

    #[test]
    fn recipient_messages_reuse_the_persisted_event_key() {
        let item = ApprovalNotificationOutbox::enqueue(
            erp_core::ids::ApprovalNotificationOutboxId::new("outbox-record"),
            "event-1",
            ApprovalNotificationEventKind::Entered,
            vec!["A".into(), "B".into()],
            ApprovalNotificationTemplateParams::new(
                "销售单".into(),
                "SO1".into(),
                "复核".into(),
                "乙".into(),
            ),
            Instant::from_unix_secs(100),
        )
        .unwrap();
        for recipient in &item.recipient_user_ids {
            let inbox = message(&item, recipient);
            assert_eq!(inbox.recipient_id, *recipient);
            assert_eq!(inbox.dedup_key, "approval:event-1");
            assert_eq!(inbox.body, "销售单 SO1：有新的待审批事项。当前环节：复核。");
            assert_eq!(inbox.href.as_deref(), Some("/workspace/tasks"));
        }
    }
}
