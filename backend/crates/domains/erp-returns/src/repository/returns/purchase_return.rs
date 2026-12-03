//! 采购退货单列表筛选/投影、版本集合与退货单、明细集合扩展。

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::common::stable::StableBase;
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId};
use erp_core::money::Amount;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{
    Executor, PageResult, Pagination, QueryFilter, Repository, Result, insert_literal_regex_filter,
};
use serde::{Deserialize, Serialize};

use super::search::{search_projected, sort_doc};
use crate::entity::returns::{PurchaseReturnLine, PurchaseReturnOrder, PurchaseReturnStatus, ReturnMode};

/// 采购退货单列表投影行。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseReturnOrderRow {
    /// 实体主键。
    pub id: String,
    /// 稳定公共字段（状态/版本归属/审计人）。
    #[serde(flatten)]
    pub stable: StableBase<PurchaseReturnStatus>,
    /// 采购退货单号。
    pub purchase_return_no: String,
    /// 原采购单。
    pub purchase_order_id: String,
    /// 客户侧依据。
    pub sales_return_case_id: Option<String>,
    /// 退货模式。
    pub return_mode: ReturnMode,
    /// 作废原因。
    #[serde(default)]
    pub void_reason: Option<String>,
    /// 出库备注。
    #[serde(default)]
    pub outbound_note: Option<String>,
    /// 结案备注。
    #[serde(default)]
    pub completion_note: Option<String>,
    /// 审批提交版本。
    #[serde(default)]
    pub approval_subject_version: u32,
    /// 拟红字应付冲减含税总额。
    #[serde(default)]
    pub debit_amount: Option<Amount>,
    /// 实际入账的红字金额。
    #[serde(default)]
    pub debit_posted_amount: Option<Amount>,
    /// 红字入账时间。
    #[serde(default)]
    pub debit_posted_at: Option<Instant>,
    /// 金额调整说明。
    #[serde(default)]
    pub amount_adjustment_reason: Option<String>,
    /// 供应商退货确认凭据。
    #[serde(default)]
    pub supplier_confirmation: Option<String>,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
}

/// 采购退货单列表筛选条件。
#[derive(Debug, Clone)]
pub struct PurchaseReturnOrderFilter {
    /// 采购退货单号模糊匹配；`None` 表示不筛选。
    pub purchase_return_no: Option<String>,
    /// 原采购单；`None` 表示不筛选。
    pub purchase_order_id: Option<PurchaseOrderId>,
    /// 退货单状态；`None` 表示不筛选。
    pub status: Option<PurchaseReturnStatus>,
    /// 页码（1 起）。
    pub page: u64,
    /// 单页条数。
    pub page_size: u32,
    /// 排序字段（白名单内有效，默认 `created_at`）。
    pub sort_by: Option<String>,
    /// 是否升序；`false` 表示降序（默认）。
    pub sort_ascending: bool,
}

impl Default for PurchaseReturnOrderFilter {
    // 初始化采购退货单筛选：第一页、每页 20 条，业务筛选默认留空，默认降序排序。
    fn default() -> Self {
        Self {
            purchase_return_no: None,
            purchase_order_id: None,
            status: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        }
    }
}

impl QueryFilter for PurchaseReturnOrderFilter {
    // 转换为 MongoDB 查询条件（自动追加未删除过滤）。
    // `purchase_return_no` 按字面量模糊匹配，来源采购单和状态按指定值精确匹配。此处只构造业务筛选，授权由读取入口的完整来源查询执行。
    fn to_doc(&self) -> Document {
        let mut filter = doc! { "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
        insert_literal_regex_filter(&mut filter, "purchase_return_no", self.purchase_return_no.as_deref());
        if let Some(status) = self.status {
            filter.insert("status", status.as_str());
        }
        if let Some(purchase_order_id) = &self.purchase_order_id {
            filter.insert("purchase_order_id", purchase_order_id.to_string());
        }
        filter
    }
}

impl Pagination for PurchaseReturnOrderFilter {
    // 向仓储分页传递页码与单页条数。
    // 不修正 `page`；`page_size` 由 `u32` 转为 `u64`。
    fn page_and_size(&self) -> (u64, u64) {
        (self.page, u64::from(self.page_size))
    }
}

/// 采购退货单集合仓储扩展。
#[allow(async_fn_in_trait)]
pub trait PurchaseReturnOrderRepositoryExt {
    /// 分页检索采购退货单列表（投影查询）。
    /// 只返回 [`PurchaseReturnOrderRow`] 所需的列表字段；采购退货单号支持字面量模糊匹配。
    /// 返回当前页投影行与满足筛选条件的总数。
    /// 沿用调用方执行器 `executor`。
    /// 传播 MongoDB 查询、游标读取或计数错误。
    async fn search_purchase_return_orders(
        &self,
        filter: &PurchaseReturnOrderFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<PurchaseReturnOrderRow>>;

    /// 装载采购退货查询的有界身份与版本集合，用于跨页一致性校验。
    /// 最多 10001 行主键与版本；调用方必须整体拒绝超限。
    /// `filter` 为与列表相同的筛选；沿用调用方执行器 `executor`。
    /// 数据库读取失败时返回仓储错误。
    /// 版本集合必须与列表同一授权条件和筛选快照。
    async fn query_purchase_return_versions(
        &self,
        filter: &PurchaseReturnOrderFilter,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnVersion>>;

    /// 查询关联指定销售退货处理单的全部未删除采购退货单。
    async fn find_by_sales_return_case(
        &self,
        case_id: &erp_core::ids::SalesReturnCaseId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnOrder>>;

    /// 批量读取指定售后单关联的全部未删除采购退货单。
    async fn find_by_sales_return_cases(
        &self,
        case_ids: &[erp_core::ids::SalesReturnCaseId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnOrder>>;

    /// 查询来源采购单的全部未删除采购退货单。
    async fn find_by_purchase_order(
        &self,
        purchase_order_id: &PurchaseOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnOrder>>;

    /// 查询来源采购单下所有未结案、未作废的未删除采购退货单。
    async fn find_open_by_purchase_order(
        &self,
        purchase_order_id: &PurchaseOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnOrder>>;
}

impl PurchaseReturnOrderRepositoryExt for Repository<'_, PurchaseReturnOrder> {
    async fn search_purchase_return_orders(
        &self,
        filter: &PurchaseReturnOrderFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<PurchaseReturnOrderRow>> {
        search_projected(
            self,
            filter,
            purchase_return_order_projection(),
            sort_doc(filter.sort_by.as_deref(), filter.sort_ascending, &["purchase_return_no", "created_at"]),
            executor,
        )
        .await
    }

    async fn query_purchase_return_versions(
        &self,
        filter: &PurchaseReturnOrderFilter,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnVersion>> {
        persistence_core::mongo_ops::find_many(
            &self.collection().clone_with_type::<PurchaseReturnVersion>(),
            filter.to_doc(),
            FindOptions::builder()
                .projection(doc! { "id": 1, "version": 1 })
                .sort(doc! { "id": 1 })
                .limit(10001)
                .build(),
            executor,
        )
        .await
    }

    async fn find_by_sales_return_case(
        &self,
        case_id: &erp_core::ids::SalesReturnCaseId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnOrder>> {
        self.find_many(
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "sales_return_case_id": case_id.to_string(),
            },
            executor,
        )
        .await
    }

    async fn find_by_sales_return_cases(
        &self,
        case_ids: &[erp_core::ids::SalesReturnCaseId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnOrder>> {
        if case_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<&str> = case_ids.iter().map(AsRef::as_ref).collect();
        self.find_many(
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "sales_return_case_id": { "$in": ids },
            },
            executor,
        )
        .await
    }

    async fn find_by_purchase_order(
        &self,
        purchase_order_id: &PurchaseOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnOrder>> {
        self.find_many(
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "purchase_order_id": purchase_order_id.as_ref(),
            },
            executor,
        )
        .await
    }

    async fn find_open_by_purchase_order(
        &self,
        purchase_order_id: &PurchaseOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnOrder>> {
        self.find_many(
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "purchase_order_id": purchase_order_id.as_ref(),
                "status": { "$nin": [PurchaseReturnStatus::Voided.as_str(), PurchaseReturnStatus::Completed.as_str()] },
            },
            executor,
        )
        .await
    }
}

/// 跨页校验使用的采购退货身份和版本。
#[derive(Debug, serde::Deserialize, Hash)]
pub struct PurchaseReturnVersion {
    /// 采购退货单稳定主键。
    pub id: String,
    /// 采购退货单乐观锁版本。
    pub version: u64,
}

/// 采购退货明细集合仓储扩展。
#[allow(async_fn_in_trait)]
pub trait PurchaseReturnLineRepositoryExt {
    /// 批量按退货单集合取回明细（`$in` 一次取回，禁止 N+1）。
    /// 返回全部匹配明细。
    /// `order_ids` 为采购退货单 ID 集合；沿用调用方执行器 `executor`。
    /// 传播 MongoDB 查询或游标读取错误。
    async fn find_lines_by_orders(
        &self,
        order_ids: &[PurchaseReturnOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnLine>>;
}

impl PurchaseReturnLineRepositoryExt for Repository<'_, PurchaseReturnLine> {
    async fn find_lines_by_orders(
        &self,
        order_ids: &[PurchaseReturnOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchaseReturnLine>> {
        if order_ids.is_empty() {
            return Ok(Vec::new());
        }
        let order_ids: Vec<String> = order_ids.iter().map(ToString::to_string).collect();
        self.find_many(doc! { "purchase_return_order_id": { "$in": order_ids } }, executor).await
    }
}

// 采购退货单列表投影字段。
fn purchase_return_order_projection() -> Document {
    doc! {
        "id": 1,
        "status": 1,
        "current_revision_id": 1,
        "created_by": 1,
        "updated_by": 1,
        "purchase_return_no": 1,
        "purchase_order_id": 1,
        "sales_return_case_id": 1,
        "return_mode": 1,
        "void_reason": 1,
        "outbound_note": 1,
        "completion_note": 1,
        "approval_subject_version": 1,
        "debit_amount": 1,
        "debit_posted_amount": 1,
        "debit_posted_at": 1,
        "amount_adjustment_reason": 1,
        "supplier_confirmation": 1,
        "version": 1,
        "created_at": 1,
    }
}

#[cfg(test)]
mod tests {
    use persistence_core::QueryFilter;

    use super::PurchaseReturnOrderFilter;
    use crate::entity::returns::PurchaseReturnStatus;

    #[test]
    fn purchase_return_filter_filters_by_order_and_status() {
        let filter = PurchaseReturnOrderFilter {
            purchase_order_id: Some(erp_core::ids::PurchaseOrderId::new("po-1")),
            status: Some(PurchaseReturnStatus::Returned),
            ..Default::default()
        };

        let document = filter.to_doc();
        assert_eq!(document.get_str("purchase_order_id").unwrap(), "po-1");
        assert_eq!(document.get_str("status").unwrap(), "returned");
    }
}
