//! 审批 outbox 到统一通知入口的组合层适配。

use std::collections::BTreeSet;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_notification::{Channel, Error, NotificationData, NotificationService};
use erp_permissions as permissions;
use erp_read_workbench::workbench::TaskQueue;
use erp_returns::dto::SalesReturnCaseView;
use erp_returns::repository::ReturnsExt;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::entity::approval_integration::ApprovalNotificationEventKind;
use erp_workflow::service::approval::execution::notification_worker::{
    ApprovalNotificationDelivery, DeliveryAttempt,
};
use erp_workflow::service::work_item::read::WorkItemSearchParams;
use erp_workflow::{ApprovalNotificationOutbox, WorkItemListParams};
use persistence_core::NoTransaction;

use super::Application;
use super::errors::{Error as ApplicationError, Result as ApplicationResult};

pub(super) struct ApprovalNotifications(NotificationService);

impl ApprovalNotifications {
    pub(super) fn new(service: NotificationService) -> Self {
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

/// 以正式任务列表相同的授权查询计算待办徽标。
/// 无列表权限返回 None；有权限时返回本人开放队列总数。
/// 授权或查询失败原样返回，不回退为零。
pub async fn todo_count(app: &Application, actor: &AuditActor) -> ApplicationResult<Option<i64>> {
    let allowed =
        app.authorization().has_permission(actor, &permissions::work_item::LIST, &mut NoTransaction).await?;
    if !allowed {
        return Ok(None);
    }
    let params: WorkItemListParams = serde_json::from_value(serde_json::json!({
        "scope": "mine", "page": 1, "page_size": 1, "timezone": "Asia/Shanghai"
    }))
    .map_err(|error| ApplicationError::Internal(error.to_string()))?;
    let page = TaskQueue::tasks_only(app.db(), app.authorization())
        .work_item_search(
            WorkItemSearchParams { base: params, filters: Some("{\"include_options\":false}".into()) },
            actor.clone(),
        )
        .await?;
    Ok(Some(page.total))
}

/// 采购异常退回售后单后，最佳努力向原售后创建人及销售单负责人投递站内信提醒。
/// 通知投递失败只记录警告日志，不影响已提交的业务事务响应。
pub async fn notify_sales_return_procurement_return(
    app: &Application,
    view: &SalesReturnCaseView,
    actor: &AuditActor,
) {
    let recipients = collect_procurement_return_recipients(app, view).await;
    let actor_label = actor
        .actor_name_snapshot()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| actor.account());
    let reason = view
        .procurement_return_reason
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("无");
    let notifications = app.notifications();
    for recipient in recipients {
        let data = NotificationData {
            dedup_key: format!("sales_return_procurement_return:{}:{}:{recipient}", view.id, view.version),
            recipient_id: recipient.clone(),
            title: "采购异常退回售后处理单".into(),
            body: format!(
                "售后处理单 {} 已被采购 {} 异常退回，原因：{}。请核对后修改或作废。",
                view.return_no, actor_label, reason
            ),
            href: Some(format!("/sales/orders/{}?section=returns", view.sales_order_id)),
        };
        if let Err(error) = notifications.notify(data, &Channel::Inbox).await {
            tracing::warn!(
                case_id = %view.id,
                recipient_id = %recipient,
                error = %error,
                "采购异常退回站内通知投递失败"
            );
        }
    }
}

async fn collect_procurement_return_recipients(
    app: &Application,
    view: &SalesReturnCaseView,
) -> BTreeSet<String> {
    let mut recipients = BTreeSet::new();
    match app.db().sales_return_cases().find_by_id(&view.id, &mut NoTransaction).await {
        Ok(Some(case)) => push_non_empty(&mut recipients, &case.stable.created_by),
        Ok(None) => {},
        Err(error) => tracing::warn!(case_id = %view.id, error = %error, "加载售后单创建人失败"),
    }
    match app.db().sales_orders().find_by_id(&view.sales_order_id, &mut NoTransaction).await {
        Ok(Some(order)) => push_non_empty(&mut recipients, &order.sales_owner_user_id),
        Ok(None) => {},
        Err(error) => {
            tracing::warn!(sales_order_id = %view.sales_order_id, error = %error, "加载销售单负责人失败");
        },
    }
    recipients
}

fn push_non_empty(recipients: &mut BTreeSet<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if !trimmed.is_empty() {
        recipients.insert(trimmed.to_owned());
    }
}
