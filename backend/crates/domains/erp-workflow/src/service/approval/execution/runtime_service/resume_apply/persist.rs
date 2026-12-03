//! 同一执行器内按固定顺序应用恢复计划。

use bpm::ids::ApprovalNodeExecutionId;
use mongodb::Database;
use persistence_core::Executor;

use super::super::super::idempotency::map_receipt_first_write_error;
use super::super::notifications::{ResumeNotificationFacts, persist_resume_notifications};
use super::super::require_cas_applied;
use super::super::tasks::{CreateOpenTasksInput, create_open_tasks};
use super::prepare::{ClosedTaskGuard, PreparedResume};
use crate::entity::work_item::WorkItemStatus;
use crate::error::{Error, Result};
use crate::ports::WorkflowAuditPort;
use crate::repository::prelude::*;
use crate::repository::{BpmExt, WorkItemExt};

// 在调用方唯一事务内保存正式事实，旧关闭任务始终保持不可变。
//
// 收据是只读验证后的第一笔物理写；其后依次推进实例、结束旧执行、
// 创建新执行及任务、写通知 outbox，最后记录审计。
//
// 全部恢复事实写入时返回 `Ok(())`。
//
// 历史任务守卫、CAS、计划不变式、唯一索引或写入失败时立即停止并由调用方回滚。
//
// `prepared`：恢复计划、CAS 版本和冻结任务、通知及审计元数据；`audit_port`：写入同一事务的审计端口。
// `executor`：调用方持有的事务执行器。
pub(super) async fn persist_resume_writes(
    db: &Database,
    prepared: &PreparedResume,
    audit_port: &dyn WorkflowAuditPort,
    executor: &mut dyn Executor,
) -> Result<()> {
    let [new_execution] = prepared.writes.created_executions.as_slice() else {
        return Err(crate::error::messages::approval::approver_restore_required());
    };
    verify_closed_resume_task(db, prepared.closed_task_guard.as_ref(), executor).await?;

    db.bpm_workflow()
        .insert_command_receipt(&prepared.writes.receipt, executor)
        .await
        .map_err(map_receipt_first_write_error)?;

    advance_resume_instance(db, prepared, executor).await?;
    end_replaced_execution(db, prepared, executor).await?;
    if !prepared.writes.created_assignees.is_empty() {
        return Err(crate::error::messages::approval::approver_restore_binding_disallowed());
    }
    db.bpm_workflow().insert_execution(new_execution, executor).await?;

    persist_resume_tasks(db, prepared, executor).await?;

    persist_resume_notifications(
        db,
        &prepared.writes,
        ResumeNotificationFacts {
            new_execution,
            submitted_by: &prepared.snapshot.payload.submitted_by,
            document_type_label: &prepared.document_type_label,
            document_no: &prepared.snapshot.payload.document_no,
        },
        prepared.now,
        executor,
    )
    .await?;
    audit_port.persist(&prepared.audit, executor).await?;
    Ok(())
}

// 写入新恢复任务前重新核对被替换节点的原任务仍关闭，且版本与所属执行仍是准备阶段的事实。
async fn verify_closed_resume_task(
    db: &Database,
    guard: Option<&ClosedTaskGuard>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(guard) = guard else {
        return Ok(());
    };
    for (task_id, expected_version) in &guard.tasks {
        let task = db
            .work_items()
            .find_document_approval_by_id(task_id, executor)
            .await?
            .ok_or_else(crate::error::messages::approval::close_approval_task_not_found)?;
        if task.status != WorkItemStatus::Closed
            || task.base.version != *expected_version
            || task.approval_node_execution_id.as_ref() != Some(&guard.execution_id)
        {
            return Err(Error::version_conflict(
                crate::error::messages::approval::CLOSE_APPROVAL_TASK_VERSION_CONFLICT,
            ));
        }
    }
    Ok(())
}

// 推进恢复后的实例时，用 CAS 核对原执行指针并同步写列表投影，使原运行责任与展示一致。
async fn advance_resume_instance(
    db: &Database,
    prepared: &PreparedResume,
    executor: &mut dyn Executor,
) -> Result<()> {
    let expected_execution_id = ApprovalNodeExecutionId::new(&prepared.ended_execution_id);
    require_cas_applied(
        db.bpm_workflow()
            .advance_instance(
                &prepared.writes.instance,
                prepared.expected_instance_version,
                &expected_execution_id,
                &prepared.list_projection,
                &prepared.actor_id,
                executor,
            )
            .await?,
        "审批实例",
    )
}

// 恢复创建新执行前按客户端持有的期望版本关闭被替换的受阻执行，不能无条件改写。
async fn end_replaced_execution(
    db: &Database,
    prepared: &PreparedResume,
    executor: &mut dyn Executor,
) -> Result<()> {
    for execution in &prepared.writes.updated_executions {
        if execution.base.id != prepared.ended_execution_id {
            return Err(crate::error::messages::approval::restore_update_failed());
        }
        require_cas_applied(
            db.bpm_workflow()
                .end_blocked_execution(execution, prepared.expected_execution_version, executor)
                .await?,
            "受阻审批执行",
        )?;
    }
    Ok(())
}

// 恢复产生的新开放任务只关联新执行，责任组织、角色和业务版本仍取原冻结主体。
async fn persist_resume_tasks(
    db: &Database,
    prepared: &PreparedResume,
    executor: &mut dyn Executor,
) -> Result<()> {
    create_open_tasks(
        db,
        CreateOpenTasksInput {
            writes: &prepared.writes,
            new_task_ids: &prepared.new_task_ids,
            owner_role: prepared.spec.owner_role.as_str(),
            owner_organization_id: &prepared.snapshot.payload.responsible_org_id,
            subject_version: &prepared.subject_version,
            business_object_id: &prepared.snapshot.business_object_id,
            now: prepared.now,
        },
        executor,
    )
    .await
}
