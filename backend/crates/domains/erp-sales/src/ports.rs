/// 销售单规则所需事实，不依赖供方领域。
pub mod sales_order {
    use async_trait::async_trait;
    use erp_core::common::time::BusinessDate;
    use erp_core::ids::SalesOrderId;
    use erp_core::money::{Amount, Quantity, UnitPrice};
    use persistence_core::Executor;

    /// One receivable account's balances; zero accounts must remain distinguishable from an empty list.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ReceivableBalanceFact {
        /// Unsettled amount of this individual account.
        pub open_total: Amount,
        /// Settled amount of this individual account.
        pub settled_total: Amount,
        /// Excess settlement of this individual account.
        pub over_settled_total: Amount,
        /// Remaining invoiceable amount of this individual account.
        pub open_invoiceable_total: Amount,
        /// Invoiced amount of this individual account.
        pub invoiced_total: Amount,
        /// Excess invoiced amount awaiting a red invoice.
        pub over_invoiced_total: Amount,
    }

    /// Supply settlement and open after-sales facts within the caller's transaction.
    #[async_trait]
    pub trait SalesMoneyProgressPort: Send + Sync {
        /// 读取该销售单全部未删除应收账户，零余额账户不得被汇总掉。
        /// 返回逐账户余额。空列表表示没有账户，与余额为零的账户不同。
        /// 失败条件：供方读取失败时原样传播，且发生在任何销售进度写入之前。
        ///
        /// 输入约定：
        /// - `sales_order_id`：销售单身份。
        async fn receivable_balances(
            &self,
            sales_order_id: &SalesOrderId,
            executor: &mut dyn Executor,
        ) -> crate::Result<Vec<ReceivableBalanceFact>>;

        /// 判断该销售单是否仍有未完成、未作废的售后单。
        async fn has_open_sales_returns(
            &self,
            sales_order_id: &SalesOrderId,
            executor: &mut dyn Executor,
        ) -> crate::Result<bool>;
    }

    /// Exact SKU and revision identities accepted by the current catalog.
    #[async_trait]
    pub trait SellableSkuPort: Send + Sync {
        /// 按请求的业务日返回当前目录接受的 SKU 与修订配对。
        /// 返回合格配对；未合格的配对保持不出现。
        /// 失败条件：仓储失败按原错误类别传播。
        ///
        /// 输入约定：
        /// - `refs`：待核对的 SKU 与修订配对。
        /// - `date`：资格业务日。
        async fn qualified_refs(
            &self,
            refs: &[(String, String)],
            date: BusinessDate,
            executor: &mut dyn Executor,
        ) -> crate::Result<Vec<(String, String)>>;
    }

    /// 自动报价需要的精确 SKU 修订与当前销售数量。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SalesReferencePriceRequest {
        /// 稳定 SKU 身份。
        pub sku_id: String,
        /// 客户端锁定的精确 SKU 修订。
        pub sku_revision_id: String,
        /// 当前销售数量。
        pub quantity: Quantity,
    }

    /// 由公司 SKU 价格规则解析的含税参考单价。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SalesReferencePriceFact {
        /// 对应的精确价格请求。
        pub request: SalesReferencePriceRequest,
        /// 根据数量确定的参考单价。
        pub unit_price_gross: UnitPrice,
    }

    /// 销售自动报价的公司 SKU 参考价事实入口。
    #[async_trait]
    pub trait SalesReferencePricePort: Send + Sync {
        /// 按精确修订与数量返回可售 SKU 的参考价，缺失项保持缺失。
        /// 返回匹配成功的参考价事实；不得使用其他修订价格替代。
        /// 失败条件：仓储与参考价转换失败原样传播。
        ///
        /// 输入约定：
        /// - `requests`：自动报价行的修订与数量
        /// - `date`：销售资格业务日
        /// - `executor`：调用方数据执行器
        async fn reference_prices(
            &self,
            requests: &[SalesReferencePriceRequest],
            date: BusinessDate,
            executor: &mut dyn Executor,
        ) -> crate::Result<Vec<SalesReferencePriceFact>>;
    }
}

/// 销售变更向组合层交付的冻结修订事实；不引用下游领域类型。
pub mod sales_review {
    use erp_core::common::time::Instant;
    use erp_core::ids::{SalesOrderId, SalesOrderRevisionId};
    use erp_core::money::Amount;

    use crate::entity::sales_order::BusinessType;

    /// 已准备正式版本的稳定来源和金额，供下游消费方显式映射。
    #[derive(Debug, Clone)]
    pub struct SalesChangeRevisionFact {
        /// 原销售单稳定标识。
        pub sales_order_id: SalesOrderId,
        /// 新正式版本标识。
        pub revision_id: SalesOrderRevisionId,
        /// 销售自身业务分类。
        pub business_type: BusinessType,
        /// 当前正式版本含税金额。
        pub current_gross: Amount,
        /// 新正式公共行含税金额合计。
        pub new_gross: Amount,
        /// 构造本次正式版本时冻结的时间。
        pub posted_at: Instant,
    }
}
/// 选品册所需的跨域事实，不依赖提供方领域。
pub mod sales_selection {
    use application_core::AuditActor;
    use async_trait::async_trait;
    use erp_core::common::time::BusinessDate;
    use erp_core::money::Amount;
    use persistence_core::Executor;

    use crate::Result;
    use crate::entity::sales_selection::{
        ImageAssetSnapshot, PoolFilterSnapshot, SelectionReferencePrices, SpecificationAttributeSnapshot,
    };

    /// 客户身份与展示名称。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SelectionCustomerFact {
        /// 客户稳定身份。
        pub id: String,
        /// 客户编号。
        pub customer_no: String,
        /// 展示名称。
        pub display_name: String,
        /// 是否启用。
        pub active: bool,
    }

    /// 可售 SKU 事实，不含成本与供应商。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SelectionSkuFact {
        /// 稳定 SKU。
        pub sku_id: String,
        /// 修订。
        pub sku_revision_id: String,
        /// SPU。
        pub product_id: String,
        /// 商品类型代码。
        pub product_kind: String,
        /// 分类；缺失为 `None`。
        pub category_id: Option<String>,
        /// 名称。
        pub name: String,
        /// 结构化规格。
        pub specification_attributes: Vec<SpecificationAttributeSnapshot>,
        /// 单位。
        pub unit: String,
        /// 主图资产。
        pub main_image_asset_id: Option<String>,
        /// 商品列表中的含税参考价。
        pub reference_prices: SelectionReferencePrices,
        /// 销售可见含税价。
        pub sales_visible_price_gross: Amount,
    }

    /// 客户事实端口。
    #[async_trait]
    pub trait SelectionCustomerPort: Send + Sync {
        /// 读取客户编号与展示名称。
        /// 返回客户事实。
        /// 不存在或停用时由调用方拒绝。
        ///
        /// 输入约定：
        /// - `customer_id`：客户身份
        async fn customer_fact(&self, customer_id: &str) -> Result<SelectionCustomerFact>;
    }

    /// 客户对象授权端口；由客户拥有领域执行完整客户检查并保留拒绝类别。
    #[async_trait]
    pub trait SelectionCustomerAccessPort: Send + Sync {
        /// 证明选品实际客户的详情资格。
        /// 结果：客户存在且详情功能、范围和完整负责人事实均满足时成功。
        /// 失败条件：客户不可见、事实不完整或授权设施失败时保留原错误。
        ///
        /// 输入约定：actor 为真实账号，customer_id 为册或创建命令的客户，executor 为原执行器。
        async fn require_detail(
            &self,
            actor: &AuditActor,
            customer_id: &str,
            executor: &mut dyn Executor,
        ) -> Result<()>;
    }

    /// 商品池事实端口。
    #[async_trait]
    pub trait SelectionCatalogPort: Send + Sync {
        /// 按筛选取出可售 SKU，调用方负责上限与排序。
        /// 返回资格投影，不含分页截断承诺。
        /// 仓储失败。
        ///
        /// 输入约定：
        /// - `filter`：规范化筛选
        /// - `as_of`：资格业务日期
        async fn collect_by_filter(
            &self,
            filter: &PoolFilterSnapshot,
            as_of: BusinessDate,
        ) -> Result<Vec<SelectionSkuFact>>;

        /// 按稳定 SKU 身份取出当前可售修订。
        /// 返回仍具备资格的 SKU；缺失项由调用方列为失效。
        /// 仓储失败。
        ///
        /// 输入约定：
        /// - `sku_ids`：勾选身份
        /// - `as_of`：资格业务日期
        async fn collect_by_ids(
            &self,
            sku_ids: &[String],
            as_of: BusinessDate,
        ) -> Result<Vec<SelectionSkuFact>>;

        /// 复核精确 SKU 修订是否仍可售。
        /// 返回仍合格的引用。
        /// 仓储失败。
        ///
        /// 输入约定：
        /// - `refs`：`(sku_id, sku_revision_id)`
        /// - `as_of`：资格业务日期
        /// - `executor`：发布用例持有的原事务执行器
        async fn qualified_refs(
            &self,
            refs: &[(String, String)],
            as_of: BusinessDate,
            executor: &mut dyn Executor,
        ) -> Result<Vec<(String, String)>>;
    }

    /// 图片快照与读取端口。
    #[async_trait]
    pub trait SelectionImagePort: Send + Sync {
        /// 把 SKU 主图复制为选品快照资产。
        /// 结果：可读时返回快照引用；不存在或不可读返回 `None`。
        /// 存储失败。
        ///
        /// 输入约定：
        /// - `source_asset_id`：原资产；空则无图
        /// - `booklet_id`：选品册
        /// - `batch_id`：批次
        async fn snapshot_image(
            &self,
            source_asset_id: Option<&str>,
            booklet_id: &str,
            batch_id: &str,
        ) -> Result<Option<ImageAssetSnapshot>>;

        /// 按快照对象键读取内容。
        /// 返回字节与内容类型。
        /// 对象不存在或读取失败。
        ///
        /// 输入约定：
        /// - `storage_object_key`：快照对象键
        async fn load_bytes(&self, storage_object_key: &str) -> Result<(Vec<u8>, String)>;
    }
}

/// 销售修订和销售变更的冻结材料读取接口。调用方先证明业务来源，并提供原执行器。
pub mod materials {
    use erp_core::file_reference::FrozenFileReference;
    use erp_query_error::Result;
    use futures_util::future::BoxFuture;
    use mongodb::Database;
    use persistence_core::Executor;

    use crate::dto::sales_order::RevisionMaterials;
    use crate::entity::sales_order::SalesOrderRevision;
    use crate::entity::sales_review::SalesChangeSubmission;

    pub type RevisionMaterialsReader = for<'a> fn(
        &'a Database,
        &'a SalesOrderRevision,
        &'a mut dyn Executor,
    ) -> BoxFuture<'a, Result<RevisionMaterials>>;
    pub type ChangeEvidenceReader = for<'a> fn(
        &'a Database,
        &'a SalesChangeSubmission,
        &'a mut dyn Executor,
    ) -> BoxFuture<'a, Result<Vec<FrozenFileReference>>>;
}
