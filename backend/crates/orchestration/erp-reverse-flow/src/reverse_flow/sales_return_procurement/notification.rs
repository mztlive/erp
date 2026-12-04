use std::collections::BTreeSet;

use application_core::AuditActor;
use erp_notification::{Channel, NotificationData, NotificationService};
use erp_returns::dto::SalesReturnCaseView;
use erp_returns::repository::ReturnsExt;
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::NoTransaction;

/// 采购异常退回售后单后，最佳努力向原售后创建人及销售单负责人投递站内信提醒。
/// 通知投递失败只记录警告日志，不影响已提交的业务事务响应。
pub(super) async fn notify_procurement_return(
    db: &Database,
    notifications: &NotificationService,
    view: &SalesReturnCaseView,
    actor: &AuditActor,
) {
    let recipients = collect_procurement_return_recipients(db, view).await;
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
    db: &Database,
    view: &SalesReturnCaseView,
) -> BTreeSet<String> {
    let mut recipients = BTreeSet::new();
    match db.sales_return_cases().find_by_id(&view.id, &mut NoTransaction).await {
        Ok(Some(case)) => push_non_empty(&mut recipients, &case.stable.created_by),
        Ok(None) => {},
        Err(error) => tracing::warn!(case_id = %view.id, error = %error, "加载售后单创建人失败"),
    }
    match db.sales_orders().find_by_id(&view.sales_order_id, &mut NoTransaction).await {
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
