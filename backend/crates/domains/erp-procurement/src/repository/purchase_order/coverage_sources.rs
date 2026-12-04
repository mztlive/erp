//! 当前采购覆盖来源；只读取采购领域拥有的集合。

use erp_core::ids::{
    PurchaseOrderRevisionId, PurchaseOrderRevisionLineId, PurchaseOrderSubmissionId, SalesOrderId,
};
use persistence_core::{Executor, Result};

use super::PurchaseOrderDomainRepository;
use crate::entity::purchase_order::{
    PurchaseLineSalesAllocation, PurchaseLineType, PurchaseOrder, PurchaseOrderRevisionLine,
    PurchaseOrderStatus, PurchaseOrderSubmissionLine,
};
use crate::repository::PurchaseOrderExt;
use crate::repository::prelude::*;

/// 采购单当前指针下的覆盖来源。
#[derive(Debug, Clone, Default)]
pub struct PurchaseCoverageSources {
    /// 未删除且参与覆盖的采购单。
    pub purchase_orders: Vec<PurchaseOrder>,
    /// 草稿类当前提交行。
    pub submission_lines: Vec<PurchaseOrderSubmissionLine>,
    /// 正式类当前版本行。
    pub purchase_revision_lines: Vec<PurchaseOrderRevisionLine>,
    /// 正式版本商品行的销售分配。
    pub allocations: Vec<PurchaseLineSalesAllocation>,
}

impl PurchaseCoverageSources {
    pub fn revisioned_order_ids(&self) -> Vec<erp_core::ids::PurchaseOrderId> {
        self.purchase_orders
            .iter()
            .filter(|order| order.stable.current_revision_id.is_some())
            .map(|order| erp_core::ids::PurchaseOrderId::new(&order.base.id))
            .collect()
    }

    pub fn into_facts(self) -> crate::entity::purchase_order::ProcurementCoverageFacts {
        crate::entity::purchase_order::ProcurementCoverageFacts {
            purchase_orders: self.purchase_orders,
            submission_lines: self.submission_lines,
            purchase_revision_lines: self.purchase_revision_lines,
            allocations: self.allocations,
            ..Default::default()
        }
    }
}

impl PurchaseOrderDomainRepository<'_> {
    /// 采购单引用的销售修订，加上采购维持登记时锁定的销售修订。
    pub async fn historical_sales_revisions(
        &self,
        sales_order_id: &SalesOrderId,
        orders: &[PurchaseOrder],
        executor: &mut dyn Executor,
    ) -> Result<(Vec<String>, std::collections::HashMap<String, String>)> {
        let updates = crate::repository::purchase_source_update::list_by_sales_order(
            self.db,
            sales_order_id.as_ref(),
            executor,
        )
        .await?;
        let maintained = crate::entity::purchase_order::maintained_baselines(orders, &updates);
        let revisions = orders
            .iter()
            .map(|order| order.sales_order_revision_id.to_string())
            .chain(maintained.values().cloned())
            .collect();
        Ok((revisions, maintained))
    }

    /// 计算销售单的当前采购覆盖前，沿调用方执行器批量读取采购单、当前提交行、当前版本行及商品行分配。
    /// 只按状态关联当前指针，不把历史提交或修订算入当前来源；缺失指针由领域规则判定，仓储错误原样返回。
    pub async fn coverage_sources(
        &self,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<PurchaseCoverageSources> {
        let purchase_orders =
            self.db.purchase_orders().find_covering_by_sales_order(sales_order_id, executor).await?;

        let submission_ids = current_pointer_ids(&purchase_orders);
        let submission_lines = self
            .db
            .purchase_order_submission_lines()
            .find_lines_by_submission_ids(&submission_ids, executor)
            .await?;

        let revision_ids = current_revision_pointer_ids(&purchase_orders);
        let purchase_revision_lines = self
            .db
            .purchase_order_revision_lines()
            .find_lines_by_revision_ids(&revision_ids, executor)
            .await?;

        let line_ids = purchase_revision_lines
            .iter()
            .filter(|line| line.line_type == PurchaseLineType::ItemService)
            .map(|line| PurchaseOrderRevisionLineId::new(line.base.id.clone()))
            .collect::<Vec<_>>();
        let allocations = self
            .db
            .purchase_line_sales_allocations()
            .find_by_purchase_revision_line_ids(&line_ids, executor)
            .await?;

        Ok(PurchaseCoverageSources {
            purchase_orders,
            submission_lines,
            purchase_revision_lines,
            allocations,
        })
    }
}

// 提取草稿类当前提交指针，保留原顺序；缺失由领域完整性校验处理。
fn current_pointer_ids(orders: &[PurchaseOrder]) -> Vec<PurchaseOrderSubmissionId> {
    orders
        .iter()
        .filter(|order| {
            matches!(
                order.stable.status,
                PurchaseOrderStatus::Draft
                    | PurchaseOrderStatus::Rejected
                    | PurchaseOrderStatus::PendingFinanceReview
                    | PurchaseOrderStatus::InApproval
            )
        })
        .filter_map(|order| {
            order.current_submission_id.as_ref().map(|id| PurchaseOrderSubmissionId::new(id.clone()))
        })
        .collect()
}

// 提取正式类当前版本指针，保留原顺序；历史和作废单不进入结果。
fn current_revision_pointer_ids(orders: &[PurchaseOrder]) -> Vec<PurchaseOrderRevisionId> {
    orders
        .iter()
        .filter(|order| {
            matches!(
                order.stable.status,
                PurchaseOrderStatus::Effective
                    | PurchaseOrderStatus::PartiallyExecuted
                    | PurchaseOrderStatus::Completed
            )
        })
        .filter_map(|order| {
            order.stable.current_revision_id.as_ref().map(|id| PurchaseOrderRevisionId::new(id.clone()))
        })
        .collect()
}
