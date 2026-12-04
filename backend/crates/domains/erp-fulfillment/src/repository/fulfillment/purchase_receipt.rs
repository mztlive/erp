//! `purchase_receipt` 采购入库单仓储：列表投影查询与按入库单号身份查询。

use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseOrderId, WarehouseId};
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, PageResult, Pagination, QueryFilter, Result};
use serde::{Deserialize, Serialize};

use super::sort_doc;
use crate::entity::fulfillment::{PurchaseReceipt, PurchaseReceiptState};

impl super::FulfillmentRepository<'_> {
    /// 只取关联采购单的草稿入库单身份，保留上限探测行。
    pub async fn draft_receipt_ids(
        &self,
        purchase_order_id: &str,
        max_items: u32,
        executor: &mut dyn Executor,
    ) -> Result<Vec<String>> {
        use crate::repository::FulfillmentExt;
        #[derive(Deserialize)]
        struct ReceiptId {
            id: String,
        }
        let filter = doc! {
            "purchase_order_id": purchase_order_id,
            "status": PurchaseReceiptState::Draft.as_str(),
            "deleted_at": entity_core::NOT_DELETED_TIMESTAMP_BSON,
        };
        let options = mongodb::options::FindOptions::builder()
            .projection(doc! {"_id": 0, "id": 1})
            .limit(i64::from(max_items) + 1)
            .build();
        let rows = persistence_core::mongo_ops::find_many(
            &self.db.purchase_receipts().collection().clone_with_type::<ReceiptId>(),
            filter,
            options,
            executor,
        )
        .await?;
        Ok(rows.into_iter().map(|row| row.id).collect())
    }
}

/// 采购入库单排序白名单（查询与测试共用）。
const PURCHASE_RECEIPT_SORT_FIELDS: &[&str] = &["created_at", "posted_at"];

/// 采购入库单列表投影行（列表接口只取必要字段，禁止返回整文档）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseReceiptRow {
    /// 实体主键。
    pub id: String,
    /// 采购入库单号。
    pub receipt_no: String,
    /// 来源采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 入库仓。
    pub warehouse_id: WarehouseId,
    /// 当前状态。
    pub status: PurchaseReceiptState,
    /// 入库过账时间。
    pub posted_at: Option<Instant>,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
}

/// 采购入库单列表筛选条件。
#[derive(Debug, Clone)]
pub struct PurchaseReceiptFilter {
    /// 来源采购单；`None` 表示不筛选。
    pub purchase_order_id: Option<PurchaseOrderId>,
    /// 单据状态；`None` 表示不筛选。
    pub status: Option<PurchaseReceiptState>,
    /// 页码（1 起）。
    pub page: u64,
    /// 单页条数。
    pub page_size: u32,
    /// 排序字段（白名单内；`None` 默认 `created_at`）。
    pub sort_by: Option<String>,
    /// 是否升序；`false` 表示降序（默认）。
    pub sort_ascending: bool,
}

impl Default for PurchaseReceiptFilter {
    // 初始化采购收货单筛选：第一页、每页 20 条，业务筛选默认留空，默认降序排序。
    fn default() -> Self {
        Self {
            purchase_order_id: None,
            status: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        }
    }
}

impl QueryFilter for PurchaseReceiptFilter {
    // 转换为 MongoDB 查询条件（自动追加未删除过滤）。
    // 有值时写入 `purchase_order_id` 与 `status`；二者皆空时只保留未删除条件。
    fn to_doc(&self) -> Document {
        let mut filter = super::active_filter();
        if let Some(purchase_order_id) = &self.purchase_order_id {
            filter.insert("purchase_order_id", purchase_order_id.to_string());
        }
        if let Some(status) = self.status {
            filter.insert("status", status.as_str());
        }
        filter
    }
}

impl Pagination for PurchaseReceiptFilter {
    // 向仓储分页传递页码与单页条数。
    fn page_and_size(&self) -> (u64, u64) {
        super::page_and_size(self.page, self.page_size)
    }
}

/// 采购入库单仓储扩展：列表投影查询与按入库单号身份查询。
#[allow(async_fn_in_trait)]
pub trait PurchaseReceiptRepositoryExt {
    /// 分页检索采购入库单列表（投影查询）。
    /// 只返回 [`PurchaseReceiptRow`] 所需的列表字段，不加载整文档；排序字段走白名单映射（`created_at`/`posted_at`），白名单外的字段名回落默认值。
    /// 返回当前页投影行与满足筛选条件的总数。
    /// 沿用调用方执行器 `executor`。
    /// 传播 MongoDB 查询、游标读取或计数错误。
    async fn search_purchase_receipts(
        &self,
        filter: &PurchaseReceiptFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<PurchaseReceiptRow>>;

    /// 按采购入库单号查找入库单（唯一单号，详情查询）。
    /// 返回匹配的未删除入库单；无匹配时返回 `None`。
    /// `receipt_no` 为采购入库单号；沿用调用方执行器 `executor`。
    /// 传播 MongoDB 查询错误。
    async fn find_by_receipt_no(
        &self,
        receipt_no: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<PurchaseReceipt>>;
}

impl PurchaseReceiptRepositoryExt for persistence_core::Repository<'_, PurchaseReceipt> {
    #[tracing::instrument(
        name = "repository.fulfillment.search_purchase_receipts",
        skip_all,
        fields(
            layer = "repository",
            domain = "fulfillment",
            db.system.name = "mongodb",
            db.collection.name = "purchase_receipts",
            db.operation.name = "search"
        )
    )]
    async fn search_purchase_receipts(
        &self,
        filter: &PurchaseReceiptFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<PurchaseReceiptRow>> {
        super::search_projected_page(
            &self.collection(),
            filter.to_doc(),
            sort_doc(filter.sort_by.as_deref(), filter.sort_ascending, PURCHASE_RECEIPT_SORT_FIELDS),
            filter.skip(),
            filter.limit(),
            purchase_receipt_projection(),
            executor,
        )
        .await
    }

    async fn find_by_receipt_no(
        &self,
        receipt_no: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<PurchaseReceipt>> {
        self.find_one_by_field("receipt_no", receipt_no, executor).await
    }
}

// 采购入库单列表投影字段。
fn purchase_receipt_projection() -> Document {
    doc! {
        "id": 1,
        "receipt_no": 1,
        "purchase_order_id": 1,
        "warehouse_id": 1,
        "status": 1,
        "posted_at": 1,
        "version": 1,
        "created_at": 1,
    }
}

#[cfg(test)]
mod tests {
    use erp_core::ids::PurchaseOrderId;
    use mongodb::bson::doc;
    use persistence_core::{Pagination, QueryFilter};

    use super::{PURCHASE_RECEIPT_SORT_FIELDS, PurchaseReceiptFilter, purchase_receipt_projection, sort_doc};
    use crate::entity::fulfillment::PurchaseReceiptState;

    #[test]
    fn receipt_filter_applies_optional_fields_and_deleted_filter() {
        let filter = PurchaseReceiptFilter {
            purchase_order_id: Some(PurchaseOrderId::new("po-1")),
            status: Some(PurchaseReceiptState::Posted),
            page: 2,
            page_size: 10,
            ..Default::default()
        };
        let document = filter.to_doc();
        assert_eq!(document.get_i64("deleted_at").unwrap(), 0);
        assert_eq!(document.get_str("purchase_order_id").unwrap(), "po-1");
        assert_eq!(document.get_str("status").unwrap(), "POSTED");

        assert_eq!(filter.skip(), 10);
        assert_eq!(filter.limit(), 10);
    }

    #[test]
    fn receipt_filter_default_is_first_page_size_20() {
        let filter = PurchaseReceiptFilter::default();
        assert_eq!((filter.page, filter.page_size), (1, 20));
        assert!(filter.purchase_order_id.is_none());
    }

    #[test]
    fn projection_and_sort_whitelist_contract() {
        let projection = purchase_receipt_projection();
        let keys: Vec<&str> = projection.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            vec![
                "id",
                "receipt_no",
                "purchase_order_id",
                "warehouse_id",
                "status",
                "posted_at",
                "version",
                "created_at",
            ],
            "列表投影必须精确等于 Row 字段集合"
        );

        assert_eq!(
            sort_doc(Some("posted_at"), true, PURCHASE_RECEIPT_SORT_FIELDS),
            doc! { "posted_at": 1 },
            "白名单内字段按调用方方向排序"
        );
        assert_eq!(
            sort_doc(Some("未知字段"), false, PURCHASE_RECEIPT_SORT_FIELDS),
            doc! { "created_at": -1 },
            "白名单外的字段名回落默认排序并保留调用方方向"
        );
    }
}
