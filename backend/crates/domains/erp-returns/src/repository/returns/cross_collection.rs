//! 跨集合多步骤事务写入：处理单/退货单与其明细必须同事务可见。

use mongodb::Database;
use persistence_core::{Executor, Result, mongo_ops};

use super::super::extensions::ReturnsExt;
use super::purchase_return::PurchaseReturnLineRepositoryExt;
use super::sales_return::SalesReturnLineRepositoryExt;
use crate::entity::returns::{PurchaseReturnLine, PurchaseReturnOrder, SalesReturnCase, SalesReturnLine};

/// `sales_return_line` 集合名（单一来源：`ReturnsExt` 关联常量）。
const SALES_RETURN_LINES: &str = <mongodb::Database as ReturnsExt>::SALES_RETURN_LINES;
/// `purchase_return_line` 集合名（单一来源：`ReturnsExt` 关联常量）。
const PURCHASE_RETURN_LINES: &str = <mongodb::Database as ReturnsExt>::PURCHASE_RETURN_LINES;

/// D21 域专用仓储：跨集合、多步骤且必须位于事务内的聚合写入。
///
/// 单一集合 CRUD 使用 [`persistence_core::Repository`] 基类；本类型只承载依赖事务的
/// 跨集合原子写入入口，由 `ReturnsExt::returns()` 访问。
pub struct ReturnsRepository<'a> {
    db: &'a Database,
}

impl<'a> ReturnsRepository<'a> {
    /// 创建域专用仓储。
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// 建立销售退货处理单与其明细（跨集合多步骤写入）。
    /// 依次写入 `sales_return_cases` 与 `sales_return_lines`，保证「处理单 + 明细」原子可见（数据模型 §6.11）。
    /// **必须收到事务执行器**：本方法不构成原子边界，传入 `NoTransaction` 时两笔写入各自自动提交，第二笔失败会留下只有处理单没有明细的半成品；
    /// Service 必须通过 `persistence_core::Transactional::with_transaction` 传入事务会话。
    /// 两笔写入都成功时无返回值。
    /// `case_entity` 为待写入的处理单；`line` 为待写入的明细。
    /// 沿用调用方当前事务的执行器 `executor`。
    /// 当唯一索引冲突（透出 [`persistence_core::Error::DuplicateKey`]，由 Service 映射为冲突语义）或 MongoDB 写入失败时返回错误。
    pub async fn create_sales_return_with_line(
        &self,
        case_entity: &SalesReturnCase,
        line: &SalesReturnLine,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.create_sales_return_with_lines(case_entity, std::slice::from_ref(line), executor).await
    }

    /// 建立销售退货/异常处理单及其全部明细（跨集合多步骤写入，须处于调用方事务内）。
    pub async fn create_sales_return_with_lines(
        &self,
        case_entity: &SalesReturnCase,
        lines: &[SalesReturnLine],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        mongo_ops::insert_one(
            &self.db.collection::<SalesReturnCase>(<mongodb::Database as ReturnsExt>::SALES_RETURN_CASES),
            case_entity,
            executor,
        )
        .await?;
        let line_collection = self.db.collection::<SalesReturnLine>(SALES_RETURN_LINES);
        for line in lines {
            mongo_ops::insert_one(&line_collection, line, executor).await?;
        }
        Ok(())
    }

    /// 建立采购退货单与其单条明细（跨集合多步骤写入）。
    pub async fn create_purchase_return_with_line(
        &self,
        order: &PurchaseReturnOrder,
        line: &PurchaseReturnLine,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.create_purchase_return_with_lines(order, std::slice::from_ref(line), executor).await
    }

    /// 建立采购退货单与其全部明细（跨集合多步骤写入，须处于调用方事务内）。
    pub async fn create_purchase_return_with_lines(
        &self,
        order: &PurchaseReturnOrder,
        lines: &[PurchaseReturnLine],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        mongo_ops::insert_one(
            &self
                .db
                .collection::<PurchaseReturnOrder>(<mongodb::Database as ReturnsExt>::PURCHASE_RETURN_ORDERS),
            order,
            executor,
        )
        .await?;
        let line_collection = self.db.collection::<PurchaseReturnLine>(PURCHASE_RETURN_LINES);
        for line in lines {
            mongo_ops::insert_one(&line_collection, line, executor).await?;
        }
        Ok(())
    }

    /// 在调用方事务内替换销售退货处理单的全部明细行（先软删除原行，再插入新行）。
    pub async fn replace_sales_return_lines(
        &self,
        case_id: &erp_core::ids::SalesReturnCaseId,
        new_lines: &[SalesReturnLine],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let repo = self.db.sales_return_lines();
        let existing = repo.find_lines_by_cases(std::slice::from_ref(case_id), executor).await?;
        for mut old in existing {
            repo.soft_delete(&mut old, executor).await?;
        }
        let line_collection = self.db.collection::<SalesReturnLine>(SALES_RETURN_LINES);
        for line in new_lines {
            mongo_ops::insert_one(&line_collection, line, executor).await?;
        }
        Ok(())
    }

    /// 在调用方事务内替换采购退货单的全部明细行（先软删除原行，再插入新行）。
    pub async fn replace_purchase_return_lines(
        &self,
        order_id: &erp_core::ids::PurchaseReturnOrderId,
        new_lines: &[PurchaseReturnLine],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let repo = self.db.purchase_return_lines();
        let existing = repo.find_lines_by_orders(std::slice::from_ref(order_id), executor).await?;
        for mut old in existing {
            repo.soft_delete(&mut old, executor).await?;
        }
        let line_collection = self.db.collection::<PurchaseReturnLine>(PURCHASE_RETURN_LINES);
        for line in new_lines {
            mongo_ops::insert_one(&line_collection, line, executor).await?;
        }
        Ok(())
    }
}
