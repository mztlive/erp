//! 授权、仓库、SKU、入库单事实与审计持久化的消费端口。

mod audit;
mod authorization;
/// SKU 身份与版本展示事实的消费端口。
mod catalog {
    use std::collections::HashMap;

    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::error::Result;

    /// Minimal SKU identity used to hydrate inventory list/detail views.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SkuFact {
        /// Stable SKU id.
        pub id: String,
        /// SKU number.
        pub sku_no: String,
        /// Current revision id used to resolve name and specification.
        pub current_revision_id: Option<String>,
    }

    /// Minimal SKU revision display fact.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SkuRevisionFact {
        /// Revision id.
        pub id: String,
        /// Current SKU name.
        pub name: String,
        /// Optional specification summary.
        pub specification: Option<String>,
    }

    /// 库存用来读取 SKU 身份、且不依赖 `erp-catalog` 的端口。
    #[async_trait]
    pub trait CatalogFactsPort: Send + Sync {
        /// 按 SKU 编码、当前名称或规格做字面量匹配。
        /// 覆盖实现在成功时返回命中的 SKU 标识；无命中时为空集合。
        /// `_q` 为待匹配的字面量；`_executor` 为调用方选择的数据访问执行器。
        /// 默认实现固定返回 `Error::Internal`（商品搜索端口未接线）。覆盖实现在商品查询失败时返回对应错误。
        async fn matching_sku_ids(
            &self,
            _q: &str,
            _executor: &mut dyn Executor,
        ) -> Result<Vec<erp_core::ids::SkuId>> {
            Err(crate::error::messages::ports::matching_sku_ids_product_failed())
        }

        /// 按标识返回 SKU 事实。
        /// 返回以 SKU 标识为键的事实映射。
        /// `ids` 为 SKU 标识；沿用调用方执行器 `executor`。
        /// 传播适配器查询错误。
        async fn skus_by_ids(
            &self,
            ids: &[String],
            executor: &mut dyn Executor,
        ) -> Result<HashMap<String, SkuFact>>;

        /// 按标识返回 SKU 版本展示事实。
        /// 返回以版本标识为键的展示事实映射。
        /// `ids` 为 SKU 版本标识；沿用调用方执行器 `executor`。
        /// 传播适配器查询错误。
        async fn sku_revisions_by_ids(
            &self,
            ids: &[String],
            executor: &mut dyn Executor,
        ) -> Result<HashMap<String, SkuRevisionFact>>;
    }

    /// Fail-closed catalog facts port used when composition has not injected an adapter.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedCatalogFacts;

    #[async_trait]
    impl CatalogFactsPort for FailClosedCatalogFacts {
        async fn skus_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, SkuFact>> {
            Err(crate::error::messages::ports::product_failed())
        }

        async fn sku_revisions_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, SkuRevisionFact>> {
            Err(crate::error::messages::ports::product_failed())
        }
    }
}
/// 流水视图使用的采购入库单号消费端口。
mod fulfillment {
    use std::collections::HashMap;

    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::error::Result;

    /// Minimal purchase-receipt identity used to hydrate movement source document numbers.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReceiptNoFact {
        /// Purchase receipt id.
        pub id: String,
        /// Receipt number.
        pub receipt_no: String,
    }

    /// 库存用来读取入库单号、且不依赖履约领域的端口。
    #[async_trait]
    pub trait FulfillmentFactsPort: Send + Sync {
        /// 按采购入库单标识返回单号。
        /// 返回以入库单标识为键的单号事实映射。
        /// `ids` 为采购入库单标识；沿用调用方执行器 `executor`。
        /// 传播适配器查询错误。
        async fn receipt_nos_by_ids(
            &self,
            ids: &[String],
            executor: &mut dyn Executor,
        ) -> Result<HashMap<String, ReceiptNoFact>>;
    }

    /// Fail-closed fulfillment facts port used when composition has not injected an adapter.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedFulfillmentFacts;

    #[async_trait]
    impl FulfillmentFactsPort for FailClosedFulfillmentFacts {
        async fn receipt_nos_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, ReceiptNoFact>> {
            Err(crate::error::messages::ports::fulfillment_failed())
        }
    }
}
mod people;
/// 仓库身份与版本展示事实的消费端口。
mod warehouse {
    use std::collections::HashMap;

    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::error::Result;

    /// Minimal warehouse identity used to hydrate inventory list/detail views.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct WarehouseFact {
        /// Stable warehouse id.
        pub id: String,
        /// Warehouse code.
        pub warehouse_code: String,
        /// Current revision id used to resolve the display name.
        pub current_revision_id: Option<String>,
    }

    /// Minimal warehouse revision display fact.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct WarehouseRevisionFact {
        /// Revision id.
        pub id: String,
        /// Current warehouse name.
        pub name: String,
    }

    /// 库存用来读取仓库身份、且不依赖 `erp-warehouse` 的端口。
    #[async_trait]
    pub trait WarehouseFactsPort: Send + Sync {
        /// 判断仓库标识是否存在。
        /// 存在时为 `true`，不存在时为 `false`。
        /// `id` 为仓库标识；沿用调用方执行器 `executor`。
        /// 传播适配器查询错误。
        async fn warehouse_exists(&self, id: &str, executor: &mut dyn Executor) -> Result<bool>;

        /// 按标识返回仓库事实。
        /// 返回以仓库标识为键的事实映射。
        /// `ids` 为仓库标识；沿用调用方执行器 `executor`。
        /// 传播适配器查询错误。
        async fn warehouses_by_ids(
            &self,
            ids: &[String],
            executor: &mut dyn Executor,
        ) -> Result<HashMap<String, WarehouseFact>>;

        /// 按标识返回仓库版本展示事实。
        /// 返回以版本标识为键的展示事实映射。
        /// `ids` 为仓库版本标识；沿用调用方执行器 `executor`。
        /// 传播适配器查询错误。
        async fn warehouse_revisions_by_ids(
            &self,
            ids: &[String],
            executor: &mut dyn Executor,
        ) -> Result<HashMap<String, WarehouseRevisionFact>>;
    }

    /// Fail-closed warehouse facts port used when composition has not injected an adapter.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedWarehouseFacts;

    #[async_trait]
    impl WarehouseFactsPort for FailClosedWarehouseFacts {
        async fn warehouse_exists(&self, _id: &str, _executor: &mut dyn Executor) -> Result<bool> {
            Err(crate::error::messages::ports::warehouse_failed())
        }

        async fn warehouses_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, WarehouseFact>> {
            Err(crate::error::messages::ports::warehouse_failed())
        }

        async fn warehouse_revisions_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, WarehouseRevisionFact>> {
            Err(crate::error::messages::ports::warehouse_failed())
        }
    }
}

pub use audit::{FailClosedAuditPort, InventoryAuditPort, PreparedInventoryAudit};
pub use authorization::{
    AuthorizationPort, InventoryAction, InventoryAuthorization, InventoryQuery, InventoryScopeMeta,
    WarehouseAvailability,
};
pub use catalog::{CatalogFactsPort, FailClosedCatalogFacts, SkuFact, SkuRevisionFact};
pub use fulfillment::{FailClosedFulfillmentFacts, FulfillmentFactsPort, ReceiptNoFact};
pub use people::{
    AdjustmentPeopleFact, AdjustmentPeopleFactsPort, FailClosedAdjustmentPeopleFactsPort,
    applicant_object_ids, intersect_object_ids, latest_snapshot_submitters, merge_adjustment_people,
};
pub use warehouse::{FailClosedWarehouseFacts, WarehouseFact, WarehouseFactsPort, WarehouseRevisionFact};
