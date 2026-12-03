//! 销售退货处理单列表筛选/投影与处理单、明细集合扩展。

use std::collections::{HashMap, HashSet};

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::common::stable::StableBase;
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerAccountId, SalesOrderId, SalesReturnCaseId};
use erp_core::money::Amount;
use mongodb::bson::{Document, doc};
use persistence_core::{
    Executor, PageResult, Pagination, QueryFilter, Repository, Result, aggregate, insert_literal_regex_filter,
};
use serde::{Deserialize, Serialize};

use super::search::{search_projected, sort_doc};
use crate::entity::returns::{
    CaseType, ResolutionMode, ReturnRoute, SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine,
};

/// 销售退货处理单列表投影行（列表接口只取必要字段，禁止返回整文档）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesReturnCaseRow {
    /// 实体主键。
    pub id: String,
    /// 稳定公共字段（状态/版本归属/审计人）。
    #[serde(flatten)]
    pub stable: StableBase<SalesReturnCaseStatus>,
    /// 退货处理号。
    pub return_no: String,
    /// 原销售单。
    pub sales_order_id: String,
    #[serde(default)]
    pub source_purchase_order_id: Option<String>,
    #[serde(default)]
    pub application_batch_id: Option<String>,
    #[serde(default)]
    pub supplier_recovery_waived_at: Option<Instant>,
    #[serde(default)]
    pub supplier_recovery_waived_by: Option<String>,
    #[serde(default)]
    pub supplier_recovery_waived_note: Option<String>,
    #[serde(default)]
    pub procurement_return_reason: Option<String>,
    /// 验收依据。
    pub acceptance_id: Option<String>,
    /// 处理类型。
    pub case_type: CaseType,
    /// 处置方式。
    #[serde(default)]
    pub resolution_mode: ResolutionMode,
    /// 原因。
    pub reason: String,
    /// 发现时间（秒级时间戳）。
    pub discovered_at: u64,
    /// 退货路线。
    pub return_route: ReturnRoute,
    /// 异常凭证附件。
    #[serde(default)]
    pub evidence_attachment_ids: Vec<String>,
    /// 作废原因。
    #[serde(default)]
    pub void_reason: Option<String>,
    /// 最近一次仓储验收备注。
    #[serde(default)]
    pub inspection_note: Option<String>,
    /// 结案备注。
    #[serde(default)]
    pub completion_note: Option<String>,
    /// 审批提交版本。
    #[serde(default)]
    pub approval_subject_version: u32,
    /// 拟红字冲减/退款含税总额。
    #[serde(default)]
    pub credit_amount: Option<Amount>,
    /// 实际入账的红字金额。
    #[serde(default)]
    pub credit_posted_amount: Option<Amount>,
    /// 红字入账时间。
    #[serde(default)]
    pub credit_posted_at: Option<Instant>,
    /// 少收确认时填写的过账调整说明。
    #[serde(default)]
    pub credit_posted_adjustment_reason: Option<String>,
    /// 留仓自售确认时间。
    #[serde(default)]
    pub keep_in_warehouse_confirmed_at: Option<Instant>,
    /// 留仓自售确认人。
    #[serde(default)]
    pub keep_in_warehouse_confirmed_by: Option<String>,
    /// 留仓自售说明。
    #[serde(default)]
    pub keep_in_warehouse_note: Option<String>,
    /// 金额调整说明。
    #[serde(default)]
    pub amount_adjustment_reason: Option<String>,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
}

/// 销售退货处理单列表筛选条件。
#[derive(Debug, Clone)]
pub struct SalesReturnCaseFilter {
    /// 退货处理号模糊匹配；`None` 表示不筛选。
    pub return_no: Option<String>,
    /// 原销售单；`None` 表示不筛选。
    pub sales_order_id: Option<SalesOrderId>,
    /// 客户；`None` 表示不筛选（跨销售单过滤时由组合查询执行）。
    pub customer_id: Option<CustomerAccountId>,
    /// 处理类型；`None` 表示不筛选。
    pub case_type: Option<CaseType>,
    /// 处置方式；`None` 表示不筛选。
    pub resolution_mode: Option<ResolutionMode>,
    /// 退货路线；`None` 表示不筛选。
    pub return_route: Option<ReturnRoute>,
    /// 处理单状态；`None` 表示不筛选。
    pub status: Option<SalesReturnCaseStatus>,
    /// 页码（1 起）。
    pub page: u64,
    /// 单页条数。
    pub page_size: u32,
    /// 排序字段（白名单内有效，默认 `created_at`）。
    pub sort_by: Option<String>,
    /// 是否升序；`false` 表示降序（默认）。
    pub sort_ascending: bool,
}

impl Default for SalesReturnCaseFilter {
    // 初始化销售退货单筛选：第一页、每页 20 条，业务筛选默认留空，默认降序排序。
    fn default() -> Self {
        Self {
            return_no: None,
            sales_order_id: None,
            customer_id: None,
            case_type: None,
            resolution_mode: None,
            return_route: None,
            status: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        }
    }
}

impl QueryFilter for SalesReturnCaseFilter {
    // 转换为 MongoDB 查询条件（自动追加未删除过滤）。
    // `return_no` 为 `Some` 时做不区分大小写的字面量模糊匹配；`sales_order_id`、`case_type`、`resolution_mode`、`return_route`、`status` 为 `Some` 时精确匹配。
    fn to_doc(&self) -> Document {
        let mut filter = doc! { "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
        insert_literal_regex_filter(&mut filter, "return_no", self.return_no.as_deref());
        if let Some(sales_order_id) = &self.sales_order_id {
            filter.insert("sales_order_id", sales_order_id.to_string());
        }
        if let Some(case_type) = self.case_type {
            filter.insert("case_type", case_type.as_str());
        }
        if let Some(resolution_mode) = self.resolution_mode {
            filter.insert("resolution_mode", resolution_mode.as_str());
        }
        if let Some(return_route) = self.return_route {
            filter.insert("return_route", return_route.as_str());
        }
        if let Some(status) = self.status {
            filter.insert("status", status.as_str());
        }
        filter
    }
}

impl Pagination for SalesReturnCaseFilter {
    // 向仓储分页传递页码与单页条数。
    // 不修正 `page`；`page_size` 由 `u32` 转为 `u64`。
    fn page_and_size(&self) -> (u64, u64) {
        (self.page, u64::from(self.page_size))
    }
}

/// 销售退货处理单集合仓储扩展。
#[allow(async_fn_in_trait)]
pub trait SalesReturnCaseRepositoryExt {
    /// 分页检索销售退货处理单列表（投影查询）。
    /// 只返回 [`SalesReturnCaseRow`] 所需的列表字段；退货处理号支持字面量模糊匹配（复用 `regex_filter`，禁止自拼正则）。
    /// 返回当前页投影行与满足筛选条件的总数。
    /// 沿用调用方执行器 `executor`。
    /// 传播 MongoDB 查询、游标读取或计数错误。
    async fn search_sales_return_cases(
        &self,
        filter: &SalesReturnCaseFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<SalesReturnCaseRow>>;

    /// 查询某销售单下全部未作废的履约异常/销售退货处理单，用于验收资格扣除异常释放量。
    async fn find_active_by_sales_order(
        &self,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesReturnCase>>;

    /// 判断销售单是否仍有关联的未完成、未作废售后单。
    async fn has_open_by_sales_order(
        &self,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<bool>;

    /// 按退货处理单业务单号精确查询未删除的销售售后/履约异常处理单。
    async fn find_by_return_no(
        &self,
        return_no: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesReturnCase>>;

    /// 按主键集合批量查询未删除的销售退货/异常处理单。
    async fn find_by_ids(&self, ids: &[String], executor: &mut dyn Executor) -> Result<Vec<SalesReturnCase>>;

    /// 返回当前存在未完结（非 Completed / 非 Voided）销售退货或异常处理单的销售单主键列表（去重）。
    async fn list_open_sales_order_ids(&self, executor: &mut dyn Executor) -> Result<Vec<String>>;

    /// 按 `(application_batch_id, sales_order_id)` 批量统计未删除销售退货处理单数量。
    async fn count_by_application_batches(
        &self,
        groups: &[(String, String)],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<(String, String), u64>>;
}

impl SalesReturnCaseRepositoryExt for Repository<'_, SalesReturnCase> {
    async fn search_sales_return_cases(
        &self,
        filter: &SalesReturnCaseFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<SalesReturnCaseRow>> {
        search_projected(
            self,
            filter,
            sales_return_case_projection(),
            sort_doc(
                filter.sort_by.as_deref(),
                filter.sort_ascending,
                &["discovered_at", "return_no", "created_at"],
            ),
            executor,
        )
        .await
    }

    async fn find_active_by_sales_order(
        &self,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesReturnCase>> {
        self.find_many(
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "sales_order_id": sales_order_id.to_string(),
                "status": { "$ne": SalesReturnCaseStatus::Voided.as_str() },
            },
            executor,
        )
        .await
    }

    async fn has_open_by_sales_order(
        &self,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        self.exists(
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "sales_order_id": sales_order_id.as_ref(),
                "status": {
                    "$nin": [
                        SalesReturnCaseStatus::Completed.as_str(),
                        SalesReturnCaseStatus::Voided.as_str(),
                    ],
                },
            },
            executor,
        )
        .await
    }

    async fn find_by_return_no(
        &self,
        return_no: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesReturnCase>> {
        self.find_one_by_field("return_no", return_no, executor).await
    }

    async fn find_by_ids(&self, ids: &[String], executor: &mut dyn Executor) -> Result<Vec<SalesReturnCase>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.find_many(
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "id": { "$in": ids },
            },
            executor,
        )
        .await
    }

    async fn list_open_sales_order_ids(&self, executor: &mut dyn Executor) -> Result<Vec<String>> {
        let rows = self
            .find_many(
                doc! {
                    "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                    "status": {
                        "$nin": [
                            SalesReturnCaseStatus::Completed.as_str(),
                            SalesReturnCaseStatus::Voided.as_str(),
                        ]
                    },
                },
                executor,
            )
            .await?;
        let mut ids: Vec<String> = rows.into_iter().map(|c| c.sales_order_id.to_string()).collect();
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    async fn count_by_application_batches(
        &self,
        groups: &[(String, String)],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<(String, String), u64>> {
        let unique: HashSet<(String, String)> = groups.iter().cloned().collect();
        if unique.is_empty() {
            return Ok(HashMap::new());
        }
        let or_filters: Vec<_> = unique
            .into_iter()
            .map(|(batch_id, sales_order_id)| {
                doc! { "application_batch_id": batch_id, "sales_order_id": sales_order_id }
            })
            .collect();
        let rows = aggregate::rows::<BatchCountRow>(
            &self.collection().clone_with_type::<BatchCountRow>(),
            vec![
                doc! { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "$or": or_filters } },
                doc! {
                    "$group": {
                        "_id": {
                            "application_batch_id": "$application_batch_id",
                            "sales_order_id": "$sales_order_id",
                        },
                        "total": { "$sum": 1_i64 },
                    }
                },
            ],
            executor,
        )
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| ((row.key.application_batch_id, row.key.sales_order_id), row.total))
            .collect())
    }
}

#[derive(Deserialize)]
struct BatchCountRow {
    #[serde(rename = "_id")]
    key: BatchCountKey,
    total: u64,
}

#[derive(Deserialize)]
struct BatchCountKey {
    application_batch_id: String,
    sales_order_id: String,
}

/// 销售退货明细集合仓储扩展。
#[allow(async_fn_in_trait)]
pub trait SalesReturnLineRepositoryExt {
    /// 批量按退货处理单集合取回明细（`$in` 一次取回，禁止 N+1）。
    /// 返回全部匹配明细。
    /// `case_ids` 为退货处理单 ID 集合；沿用调用方执行器 `executor`。
    /// 传播 MongoDB 查询或游标读取错误。
    async fn find_lines_by_cases(
        &self,
        case_ids: &[SalesReturnCaseId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesReturnLine>>;

    /// 查询同一原发货行的退货明细，供实际成本冲减累计使用。
    async fn lines_for_shipment_cost(
        &self,
        shipment_line_id: &str,
        sales_line_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesReturnLine>>;
}

impl SalesReturnLineRepositoryExt for Repository<'_, SalesReturnLine> {
    async fn find_lines_by_cases(
        &self,
        case_ids: &[SalesReturnCaseId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesReturnLine>> {
        if case_ids.is_empty() {
            return Ok(Vec::new());
        }
        let case_ids: Vec<String> = case_ids.iter().map(ToString::to_string).collect();
        self.find_many(doc! { "sales_return_case_id": { "$in": case_ids } }, executor).await
    }

    async fn lines_for_shipment_cost(
        &self,
        shipment_line_id: &str,
        sales_line_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesReturnLine>> {
        self.find_many(
            doc! {
                "sales_order_line_id": sales_line_id,
                "source_fulfillment_line_id": shipment_line_id,
                "source_fulfillment_fact_type": { "$in": ["DELIVERY", "delivery", null] },
            },
            executor,
        )
        .await
    }
}

// 销售退货处理单列表投影字段。
fn sales_return_case_projection() -> Document {
    doc! {
        "id": 1,
        "status": 1,
        "current_revision_id": 1,
        "created_by": 1,
        "updated_by": 1,
        "return_no": 1,
        "sales_order_id": 1,
        "source_purchase_order_id": 1,
        "application_batch_id": 1,
        "supplier_recovery_waived_at": 1,
        "supplier_recovery_waived_by": 1,
        "supplier_recovery_waived_note": 1,
        "procurement_return_reason": 1,
        "acceptance_id": 1,
        "case_type": 1,
        "resolution_mode": 1,
        "reason": 1,
        "discovered_at": 1,
        "return_route": 1,
        "evidence_attachment_ids": 1,
        "void_reason": 1,
        "inspection_note": 1,
        "completion_note": 1,
        "approval_subject_version": 1,
        "credit_amount": 1,
        "credit_posted_amount": 1,
        "credit_posted_at": 1,
        "credit_posted_adjustment_reason": 1,
        "keep_in_warehouse_confirmed_at": 1,
        "keep_in_warehouse_confirmed_by": 1,
        "keep_in_warehouse_note": 1,
        "amount_adjustment_reason": 1,
        "version": 1,
        "created_at": 1,
    }
}

#[cfg(test)]
mod tests {
    use persistence_core::QueryFilter;

    use super::SalesReturnCaseFilter;
    use crate::entity::returns::CaseType;

    #[test]
    fn case_filter_applies_optional_fields_and_deleted_filter() {
        let filter = SalesReturnCaseFilter {
            return_no: Some("RT-2026".to_string()),
            sales_order_id: Some(erp_core::ids::SalesOrderId::new("so-1")),
            status: Some(crate::entity::returns::SalesReturnCaseStatus::Processing),
            ..Default::default()
        };

        let document = filter.to_doc();
        assert_eq!(document.get_i64("deleted_at").unwrap(), 0);
        assert_eq!(document.get_str("sales_order_id").unwrap(), "so-1");
        assert_eq!(document.get_str("status").unwrap(), "processing");
        let regex = document.get_document("return_no").unwrap();
        assert_eq!(regex.get_str("$regex").unwrap(), "RT\\-2026");
    }

    #[test]
    fn case_filter_type_field_roundtrips_through_entity_enum() {
        let _ = CaseType::Return;
        assert_eq!(CaseType::Shortage.as_str(), "shortage");
    }
}
