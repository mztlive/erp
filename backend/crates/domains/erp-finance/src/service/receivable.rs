//! 应收财务操作与确定性的命令准备。
//! 跨域事务和工作流命令由财务过账流程持有。

pub mod customer_receipt_commit;
pub mod invoice_commit;
pub mod mapping;

pub mod customer_receipt_posting;
pub mod invoice_posting;
pub mod receipt_capacity;
pub mod red_invoice_plan;

mod invoice_query;

/// 仅财务域的应收查询，以及不依赖事务的应用操作。
pub struct ReceivableService {
    db: mongodb::Database,
}

impl ReceivableService {
    /// 用给定数据库句柄构造应收财务服务。
    ///
    /// 构造本身不读取、不写入，也不划定事务边界。
    /// 返回未开始任何读写的服务实例。
    ///
    /// 输入约定：
    /// - `db`：财务领域数据库。
    pub fn new(db: mongodb::Database) -> Self {
        Self { db }
    }
}

pub mod red_invoice_posting;

pub mod initial_account;

pub mod sales_change;
pub mod sales_return_reduction;

pub mod receipt_reversal;

pub mod customer_refund;

impl ReceivableService {
    /// 读取应收分配与关联单据。任一引用缺失时拒绝交付不完整的票款记录。
    pub async fn account_records(
        &self,
        account_id: &erp_core::ids::ReceivableAccountId,
        executor: &mut dyn persistence_core::Executor,
    ) -> crate::Result<crate::repository::receivable::ReceivableSnapshotFacts> {
        use crate::repository::ReceivableExt;
        let facts = self.db.receivable().receivable_snapshot_facts(account_id, executor).await?;
        if facts.receipts.len() != facts.expected_receipt_count {
            return Err(crate::error::messages::receivable::referenced_receipt_not_found());
        }
        if facts.invoices.len() != facts.expected_invoice_count {
            return Err(crate::error::messages::receivable::referenced_invoice_not_found());
        }
        Ok(facts)
    }
}
