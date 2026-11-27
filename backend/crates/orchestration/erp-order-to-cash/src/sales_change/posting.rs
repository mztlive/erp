//! 销售变更同事务写入合同；生产与纯替身共同执行相同编排函数。

use application_core::AuditActor;
use async_trait::async_trait;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_core::ids::{ReceivableAccountId, SalesOrderId};
use erp_finance::service::receivable::sales_change::{
    SalesChangeReceivableInput, SalesChangeReceivableWrite, prepare_sales_change_receivable,
};
use erp_finance_posting::finance_posting::receivable::{SalesInvoiceTaskChange, sync_sales_invoice_task};
use erp_read_models::fulfillment_center::repository::{
    AcceptanceFulfillmentProgress, load_customer_acceptance_progress,
};
use erp_read_models::sales_money_progress::SalesMoneyProgressReader;
use erp_sales::entity::sales_order::FulfillmentProgress;
use erp_sales::service::sales_order::progress::update_sales_order_money_progress;
use erp_sales::service::sales_review::EffectiveChangeWrite;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use super::fulfillment_guard::ensure_fulfillment_floor;
use super::procurement::EffectiveChangeIdentity;
use crate::services::SalesServices;
use crate::{Error, Result};

/// 销售变更最终生效的最小写入能力；不得在实现内另开事务。
#[async_trait]
trait SalesChangePostingPort: Send {
    // 变更最终通过时先写新的销售正式版本，后续应收差额和任务步骤沿用同一执行器。
    async fn revision(&mut self, executor: &mut dyn Executor) -> Result<()>;
    // 写入差额并更新卡券复核及开票任务。
    async fn receivable_and_tasks(&mut self, executor: &mut dyn Executor) -> Result<()>;
    // 在财务和任务成功之后推进变更状态。
    async fn change(&mut self, executor: &mut dyn Executor) -> Result<()>;
    // 新版本生效后撤回受影响的审批中采购，并同步采购依据更新与供给分配任务。
    async fn procurement(&mut self, executor: &mut dyn Executor) -> Result<()>;
    // 新版本数量变化后重算履约验收进度，全部满足时自动关闭开放的客户验收待办。
    async fn acceptance(&mut self, executor: &mut dyn Executor) -> Result<()>;
    // 成功审计只在销售、应收、状态、采购及验收联动全部成功后写入。
    async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()>;
}

// 依次写入销售修订、应收差额及工作项、变更状态、采购联动、验收进度收敛与审计；任何失败原样传播。
async fn post(port: &mut impl SalesChangePostingPort, executor: &mut dyn Executor) -> Result<()> {
    port.revision(executor).await?;
    port.receivable_and_tasks(executor).await?;
    port.change(executor).await?;
    port.procurement(executor).await?;
    port.acceptance(executor).await?;
    port.audit(executor).await
}

/// 生产适配器持有一次性销售写入计划和组合层构造的审计。
struct DatabasePosting<'a> {
    services: &'a SalesServices,
    db: &'a Database,
    write: EffectiveChangeWrite,
    delta: Option<SalesChangeReceivableWrite>,
    audit: &'a erp_audit::AuditLog,
    actor: &'a AuditActor,
}

#[async_trait]
impl SalesChangePostingPort for DatabasePosting<'_> {
    async fn revision(&mut self, executor: &mut dyn Executor) -> Result<()> {
        if let Some(quantities) = self.write.goods_quantities() {
            ensure_fulfillment_floor(
                self.db,
                &SalesOrderId::new(self.write.sales_order_id()),
                self.write.base_revision_id(),
                quantities.iter().map(|(line, quantity)| (line, *quantity)),
                executor,
            )
            .await?;
        }
        Ok(self.write.persist_revision(self.db, executor).await?)
    }
    async fn receivable_and_tasks(&mut self, executor: &mut dyn Executor) -> Result<()> {
        if let Some(delta) = self.delta.take() {
            write_receivable_delta(self.db, delta, executor).await?;
        }
        Ok(())
    }
    async fn change(&mut self, executor: &mut dyn Executor) -> Result<()> {
        Ok(self.write.persist_change(self.db, executor).await?)
    }
    async fn procurement(&mut self, executor: &mut dyn Executor) -> Result<()> {
        EffectiveChangeIdentity::of(&self.write)
            .sync_procurement(self.db, self.services, self.actor, executor)
            .await
    }
    async fn acceptance(&mut self, executor: &mut dyn Executor) -> Result<()> {
        let sales_order_id = SalesOrderId::new(self.write.sales_order_id());
        sync_acceptance_after_sales_change(self.db, &sales_order_id, self.actor.id(), executor).await
    }
    async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_log(self.db, self.audit, executor).await?;
        Ok(())
    }
}

// 销售改单生效后重算实物及服务销售单的验收履约进度；若无剩余待验量，自动完成开放的客户验收待办。
async fn sync_acceptance_after_sales_change(
    db: &Database,
    sales_order_id: &SalesOrderId,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(progress) = load_customer_acceptance_progress(db, executor, sales_order_id).await? else {
        return Ok(());
    };
    let fulfillment = match progress.progress {
        AcceptanceFulfillmentProgress::NotStarted => FulfillmentProgress::NotStarted,
        AcceptanceFulfillmentProgress::PartiallyFulfilled => FulfillmentProgress::PartiallyFulfilled,
        AcceptanceFulfillmentProgress::Completed => FulfillmentProgress::Completed,
    };
    update_sales_order_money_progress(
        db,
        &SalesMoneyProgressReader::new(db.clone()),
        executor,
        sales_order_id,
        actor_id.to_string(),
        Some(fulfillment),
    )
    .await?;

    if !progress.has_remaining_eligible {
        let active =
            db.work_items().list_active_by_object("sales_order", sales_order_id.as_ref(), executor).await?;
        for mut task in active
            .into_iter()
            .filter(|item| item.work_item_type == WorkItemType::CustomerAcceptanceRegistration)
        {
            task.complete_by_domain_command(actor_id, Instant::now())?;
            db.work_items().update(&mut task, executor).await?;
        }
    }
    Ok(())
}

// 使用传入 Executor 执行真实销售变更写入路径。
//
// `write` 为已准备的生效写入；`delta` 为非零应收差额；没有差额时为 `None`；`audit` 为同一执行器中最后写入的审计日志；`actor` 为触发生效的审批人，记为受影响采购的撤回人；
// 沿用原事务的执行器。顺序为销售修订、应收差额及任务、变更状态、采购联动、审计。任一步失败时返回该错误并停止后续写入。
pub(super) async fn persist_effective_writes(
    db: &Database,
    services: &SalesServices,
    write: EffectiveChangeWrite,
    delta: Option<SalesChangeReceivableWrite>,
    audit: &erp_audit::AuditLog,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    post(&mut DatabasePosting { db, services, write, delta, audit, actor }, executor).await
}

// 写入应收差额分录。仓储失败时返回错误。
async fn write_receivable_delta(
    db: &mongodb::Database,
    mut delta: SalesChangeReceivableWrite,
    executor: &mut dyn Executor,
) -> Result<()> {
    let direction = delta.direction();
    delta.persist(db, executor).await?;

    let account = delta.account();
    let account_id = ReceivableAccountId::new(account.base.id.clone());
    let change = match direction {
        erp_finance::entity::receivable::EntryDirection::Increase => {
            SalesInvoiceTaskChange::ReceivableIncreased
        },
        erp_finance::entity::receivable::EntryDirection::Decrease => {
            SalesInvoiceTaskChange::ReceivableDecreased
        },
    };
    sync_sales_invoice_task(db, &account_id, change, executor).await.map_err(Error::from)
}

// 在原销售准备完成后读取主应收子账，沿用调用方事务执行器以保证读写快照一致。
//
// `write` 为已准备的生效写入；`actor` 为当前操作人，写入应收更新人；`executor` 为调用方事务执行器。
// 返回非零差额的应收写入。新旧金额相等时为 `None`，不产生分录。
//
// 生效事实无法读取、金额不合法、正式应收子账缺失或仓储读取失败时返回对应错误。
pub(super) async fn prepare_receivable_delta(
    db: &Database,
    write: &EffectiveChangeWrite,
    actor: &application_core::AuditActor,
    executor: &mut dyn Executor,
) -> Result<Option<SalesChangeReceivableWrite>> {
    let fact = write.revision_fact()?;
    let business_type = match fact.business_type {
        erp_sales::entity::sales_order::BusinessType::GoodsService => {
            erp_finance::entity::receivable::SalesBusinessTypeFact::GoodsService
        },
        erp_sales::entity::sales_order::BusinessType::Voucher => {
            erp_finance::entity::receivable::SalesBusinessTypeFact::Voucher
        },
    };

    Ok(prepare_sales_change_receivable(
        db,
        SalesChangeReceivableInput {
            sales_order_id: fact.sales_order_id,
            revision_id: fact.revision_id,
            business_type,
            current_gross: fact.current_gross,
            new_gross: fact.new_gross,
            posted_at: fact.posted_at,
            updated_by: actor.id().to_string(),
        },
        executor,
    )
    .await?)
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use persistence_core::{Executor, ReadExecutor};

    use super::{SalesChangePostingPort, post};
    use crate::{Error, Result};

    // 非零大小保证执行器地址能够区分不同实例。
    type TestExecutor = ReadExecutor;

    #[derive(Default)]
    struct RecordingPosting {
        events: Vec<&'static str>,
        executors: Vec<usize>,
        fail: Option<&'static str>,
    }
    impl RecordingPosting {
        fn record(&mut self, step: &'static str, executor: &mut dyn Executor) -> Result<()> {
            self.events.push(step);
            self.executors.push(executor as *mut dyn Executor as *mut () as usize);
            if self.fail == Some(step) {
                return Err(Error::ConflictError(step.to_string()));
            }
            Ok(())
        }
    }
    #[async_trait]
    impl SalesChangePostingPort for RecordingPosting {
        async fn revision(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("revision", executor)
        }
        async fn receivable_and_tasks(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("receivable_and_tasks", executor)
        }
        async fn change(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("change", executor)
        }
        async fn procurement(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("procurement", executor)
        }
        async fn acceptance(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("acceptance", executor)
        }
        async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("audit", executor)
        }
    }

    // 采购与验收联动在新版本与变更状态写入之后、审计之前，与其他写入共用同一执行器。
    #[tokio::test]
    async fn formal_revision_finance_tasks_change_procurement_and_audit_share_executor_in_order() {
        let mut port = RecordingPosting::default();
        let mut executor = TestExecutor::default();
        let expected = &mut executor as *mut TestExecutor as usize;

        post(&mut port, &mut executor).await.unwrap();
        assert_eq!(
            port.events,
            ["revision", "receivable_and_tasks", "change", "procurement", "acceptance", "audit"]
        );
        assert_eq!(port.executors, vec![expected; 6]);
    }

    // 任一步失败（含采购撤回 CAS 冲突或验收进度刷新失败）即停止后续写入，销售变更不生效。
    #[tokio::test]
    async fn every_failure_keeps_error_category_and_stops_later_writes() {
        let steps = ["revision", "receivable_and_tasks", "change", "procurement", "acceptance", "audit"];
        for (index, failed_step) in steps.iter().enumerate() {
            let mut port = RecordingPosting { fail: Some(*failed_step), ..Default::default() };
            let error = post(&mut port, &mut TestExecutor::default()).await.unwrap_err();
            assert!(matches!(error, Error::ConflictError(ref message) if message.as_str() == *failed_step));
            assert_eq!(port.events, steps[..=index]);
        }
    }
}
