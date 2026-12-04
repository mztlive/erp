//! 库存展示事实端口。生产适配器复用各事实拥有域的读取 API。

/// SKU 身份与版本展示事实的消费端口。
mod catalog {
    use std::collections::HashMap;

    use async_trait::async_trait;
    use persistence_core::Executor;

    use erp_inventory::Result;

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
            Err(crate::errors::matching_sku_ids_product_failed())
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
    #[cfg(test)]
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedCatalogFacts;

    #[cfg(test)]
    #[async_trait]
    impl CatalogFactsPort for FailClosedCatalogFacts {
        async fn skus_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, SkuFact>> {
            Err(crate::errors::product_failed())
        }

        async fn sku_revisions_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, SkuRevisionFact>> {
            Err(crate::errors::product_failed())
        }
    }
}
/// 流水视图使用的采购入库单号消费端口。
mod fulfillment {
    use std::collections::HashMap;

    use async_trait::async_trait;
    use persistence_core::Executor;

    use erp_inventory::Result;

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
    #[cfg(test)]
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedFulfillmentFacts;

    #[cfg(test)]
    #[async_trait]
    impl FulfillmentFactsPort for FailClosedFulfillmentFacts {
        async fn receipt_nos_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, ReceiptNoFact>> {
            Err(crate::errors::fulfillment_failed())
        }
    }
}
/// 仓库身份与版本展示事实的消费端口。
mod warehouse {
    use std::collections::HashMap;

    use async_trait::async_trait;
    use persistence_core::Executor;

    use erp_inventory::Result;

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
    #[cfg(test)]
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedWarehouseFacts;

    #[cfg(test)]
    #[async_trait]
    impl WarehouseFactsPort for FailClosedWarehouseFacts {
        async fn warehouses_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, WarehouseFact>> {
            Err(crate::errors::warehouse_failed())
        }

        async fn warehouse_revisions_by_ids(
            &self,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<HashMap<String, WarehouseRevisionFact>> {
            Err(crate::errors::warehouse_failed())
        }
    }
}

pub(super) use catalog::{CatalogFactsPort, SkuFact, SkuRevisionFact};
pub(super) use fulfillment::{FulfillmentFactsPort, ReceiptNoFact};
pub(super) use warehouse::{WarehouseFact, WarehouseFactsPort, WarehouseRevisionFact};

#[cfg(test)]
pub(super) use catalog::FailClosedCatalogFacts;
#[cfg(test)]
pub(super) use fulfillment::FailClosedFulfillmentFacts;
#[cfg(test)]
pub(super) use warehouse::FailClosedWarehouseFacts;

use std::collections::BTreeSet;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_inventory::{InventoryAction, InventoryAuthorization, Result};
use persistence_core::Executor;

/// 库存台账的查询凭证、仓库资格与按钮可用范围。
#[async_trait]
pub(super) trait InventoryLedgerAuthorization: Send + Sync {
    /// 在调用方执行器快照上返回 `actor` 的库存仓库范围。
    /// 返回该操作者的库存授权快照。
    /// `action` 为当前读取阶段唯一使用的动作；沿用调用方执行器 `executor`。
    /// 身份、策略或数据范围查询失败时返回对应错误。
    async fn authorize(
        &self,
        actor: &AuditActor,
        action: InventoryAction,
        executor: &mut dyn Executor,
    ) -> Result<InventoryAuthorization>;

    /// 在原执行器检查实际仓库的动作资格。
    /// 功能、同角色附加资格和仓库范围均成立时成功。
    /// actor、action、warehouse 为真实账号、固定动作及实际仓库；executor 为原执行器。
    /// 无权、仓库缺失或设施读取失败时拒绝。
    async fn require_warehouse(
        &self,
        actor: &AuditActor,
        action: InventoryAction,
        warehouse: &str,
        executor: &mut dyn Executor,
    ) -> Result<()>;

    /// 查询当前展示批次内有动作资格的仓库。
    /// 已授权的候选子集；不枚举账号全部授权仓库。
    /// actor、action 为真实账号及固定动作，ids 只含当前页仓库，executor 为原读取执行器。
    /// 设施或授权版本变化失败；普通无权返回空集合。
    async fn allowed_warehouses(
        &self,
        actor: &AuditActor,
        action: InventoryAction,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<BTreeSet<String>>;
}
