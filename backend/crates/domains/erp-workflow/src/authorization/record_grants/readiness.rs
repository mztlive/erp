//! 按当前业务事实查询读取授权的生成状态。
use erp_identity::Result;
use erp_identity::entity::resource_access::{GrantRule, SourceKey};
use erp_identity::service::resource_access::GrantEventService;
use mongodb::Database;
use persistence_core::Executor;

use super::compute_source;
use erp_runtime_ports::invoice_grants::InvoiceGrantFinance;

/// 检查账号的首次开票审批与后续转派来源，任一已核实来源待生成才返回 `true`。
/// 复用调用方的执行器，事实错配和读取失败保持原错误。
pub async fn invoice_pending(
    db: &Database,
    request_id: &str,
    recipient: &str,
    finance: &dyn InvoiceGrantFinance,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let initial = GrantRule::InvoiceApproved.source_key(request_id, recipient);
    if source_readiness(db, &initial, finance, executor).await? == GrantReadiness::NotReady {
        return Ok(true);
    }

    let Some(request) = finance.request(request_id, executor).await? else {
        return Ok(false);
    };
    let Some(task_id) = request.task_id else {
        return Ok(false);
    };
    let reassigned = GrantRule::InvoiceTaskReassigned.source_key(task_id, recipient);
    Ok(source_readiness(db, &reassigned, finance, executor).await? == GrantReadiness::NotReady)
}

/// 仅表示读取授权生成状态，不授予功能权限或办理资格。
#[derive(Debug, PartialEq, Eq)]
enum GrantReadiness {
    Absent,
    NotReady,
    Ready,
    Terminated,
}

/// 按服务端确定的来源查找正式事件，并用同一执行器重算目标，与当前来源版本和目标对比，区分不存在、待生成、已就绪和已终止。
/// 没有正式事件返回 `Absent`；账号失效、关联损坏或读取失败不得当作待生成，也不能以就绪结果替代访问授权。
async fn source_readiness(
    db: &Database,
    source: &SourceKey,
    finance: &dyn InvoiceGrantFinance,
    executor: &mut dyn Executor,
) -> Result<GrantReadiness> {
    let queue = GrantEventService::new(db.clone());
    let Some(expected) = queue.source_event(source, executor).await? else {
        return Ok(GrantReadiness::Absent);
    };
    let Some(event) = queue.event(&expected, executor).await? else {
        return Ok(GrantReadiness::Absent);
    };

    let update = compute_source(db, &event, finance, executor).await?;
    let source = queue.source(&event.source, executor).await?;
    Ok(match source {
        Some(s) if s.terminated => GrantReadiness::Terminated,
        Some(s)
            if s.fact_version == update.fact_version
                && s.rule_version == update.rule_version
                && s.targets == update.targets =>
        {
            GrantReadiness::Ready
        },
        _ => GrantReadiness::NotReady,
    })
}

/// 仅把正在生成的正式订单分派标记为未就绪，其他状态继续交由原授权检查处理。
pub async fn approval_readiness(
    db: &Database,
    recipient: &str,
    source: &crate::ports::OrderTaskSource,
    instance_id: &str,
    finance: &dyn InvoiceGrantFinance,
    executor: &mut dyn Executor,
) -> crate::Result<()> {
    let rule = match source {
        crate::ports::OrderTaskSource::Sales(_) => GrantRule::SalesOrderApprovalAssigned,
        crate::ports::OrderTaskSource::Purchase(_) => GrantRule::PurchaseOrderApprovalAssigned,
    };
    let key = rule.source_key(instance_id, recipient);
    if source_readiness(db, &key, finance, executor).await? == GrantReadiness::NotReady {
        return Err(crate::Error::Coded(crate::ErrorCode::ResourceAuthorizationNotReady));
    }
    Ok(())
}
