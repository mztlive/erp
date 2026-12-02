//! 采购公开合同。

/// 采购变更消费的来源销售最小事实；提供方在流程中显式映射。
pub mod change {
    use erp_core::ids::SkuId;

    /// 当前销售版本行的稳定引用；键由调用方保持原稳定销售行 ID。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CurrentSalesRevisionLineFact {
        /// 当前销售正式版本行 ID，原缺稳定行规则由采购判断。
        pub revision_line_id: String,
        /// 精确当前正式销售商品行的 SKU 身份。
        pub sku_id: SkuId,
    }
}
/// 当前采购覆盖所需外域事实加载合同。
pub mod coverage {
    use async_trait::async_trait;
    use erp_core::ids::{SalesOrderId, SalesOrderRevisionId};
    use persistence_core::Executor;

    use crate::entity::purchase_order::ProcurementCoverageFacts;
    /// 提供方组合当前修订、采购本域来源及现有库存事实；不得开启新事务。
    #[async_trait]
    pub trait ProcurementCoveragePort: Send + Sync {
        /// 加载当前采购覆盖事实，保留缺失语义并复用调用方执行器。
        ///
        /// 返回组合后的 `ProcurementCoverageFacts`。修订或版本文档缺失时由 `revision` 为空表达，不改写成错误。
        /// 提供方读取失败时返回对应错误。
        ///
        /// - `revision_id`：销售订单当前修订。
        /// - `executor`：调用方执行器；实现不得另开事务。
        async fn load_procurement_coverage_facts(
            &self,
            revision_id: &SalesOrderRevisionId,
            sales_order_id: &SalesOrderId,
            executor: &mut dyn Executor,
        ) -> crate::Result<ProcurementCoverageFacts>;
    }
}
/// 采购创建与提交时的供应商资格和商务条件合同。
pub mod creation_basis {
    use async_trait::async_trait;
    use erp_core::common::time::BusinessDate;
    use erp_core::ids::SupplierAccountId;
    use persistence_core::Executor;

    use crate::entity::facts::{PaymentTermFact, SupplierRoleFact};
    use crate::entity::purchase_order::PurchaseType;
    /// 委派供应商资格、事实与受控付款代码解析；采购决定验证顺序和快照构造。
    #[async_trait]
    pub trait CreationBasisSupplierPort: Send + Sync {
        /// 在提交事务中复核本采购类型的供应商能力和已关联合同。
        ///
        /// 资格满足时无返回值。资格不满足或事实读取失败时返回原错误，禁止继续提交。
        ///
        /// `on_date` 为资格判定的业务日期。
        async fn ensure_qualified(
            &self,
            supplier_id: &SupplierAccountId,
            purchase_type: PurchaseType,
            on_date: BusinessDate,
            executor: &mut dyn Executor,
        ) -> crate::Result<()>;
        /// 在调用方事务中重读供应商；缺失保留 `None`。
        ///
        /// 找到供应商时返回其商务修订指针事实；供应商不存在时返回 `None`。读取供应商失败时返回对应错误。
        async fn supplier_role(
            &self,
            supplier_id: &SupplierAccountId,
            executor: &mut dyn Executor,
        ) -> crate::Result<Option<SupplierRoleFact>>;
        /// 调用供应商领域唯一解析器解析付款条件；不能复制代码别名规则。
        ///
        /// 返回供应商领域解析后的 `PaymentTermFact`。代码无法按供应商付款条件规则解析时返回对应错误。
        fn payment_term(&self, code: &str) -> erp_core::Result<PaymentTermFact>;
        /// 先分离历史快照附带的经营类目，再解析付款条件。
        ///
        /// 返回分离经营类目后的 `PaymentTermFact`。分离后的付款条件代码无法解析时返回对应错误。
        ///
        /// `code` 为可能附带经营类目的历史快照文本。
        fn payment_snapshot(&self, code: &str) -> erp_core::Result<PaymentTermFact>;
    }
}
pub mod data_scope;
/// 采购责任解析和规则维护实际消费的外域事实合同。
pub mod procurement_responsibility {
    use async_trait::async_trait;
    use erp_core::ids::{ProductCategoryId, SkuId};
    use erp_identity::AccountSummary;
    use persistence_core::Executor;

    use crate::entity::procurement_responsibility::ProcurementCatalogBundle;

    /// 目录和身份事实只读端口；实现不得授权，也不得替换事务执行器。
    #[async_trait]
    pub trait ProcurementResponsibilityFactsPort: Send + Sync {
        /// 批量加载目录图；完整性和分类环由采购领域检查。
        ///
        /// 返回 SKU、商品、修订与可达分类组成的目录包。目录读取失败时返回仓储错误。
        ///
        /// 使用调用方执行器；实现不得替换。
        async fn load_catalog(
            &self,
            sku_ids: &[SkuId],
            executor: &mut dyn Executor,
        ) -> persistence_core::Result<ProcurementCatalogBundle>;
        /// 批量加载指定负责人；保留缺失值并返回身份域账号摘要。
        ///
        /// 返回读取到的负责人事实，不补造缺失账号；后台资格由摘要方法统一判断。账号读取失败时返回仓储错误。
        ///
        /// 使用调用方执行器；实现不得替换。
        async fn load_owners(
            &self,
            owner_ids: &[String],
            executor: &mut dyn Executor,
        ) -> persistence_core::Result<Vec<AccountSummary>>;
        /// 读取指定负责人，不按姓名或当前规则推断身份。
        ///
        /// 找到账号时返回其资格事实；账号不存在时返回 `None`。账号读取失败时返回仓储错误。
        ///
        /// 使用调用方执行器；实现不得替换。
        async fn load_owner(
            &self,
            owner_id: &str,
            executor: &mut dyn Executor,
        ) -> persistence_core::Result<Option<AccountSummary>>;
        /// 在原前置校验或调用方事务中检查 SKU 引用是否存在。
        ///
        /// 引用存在时为 `true`，否则为 `false`。读取失败时返回仓储错误。
        ///
        /// 使用调用方执行器；实现不得替换。
        async fn sku_exists(&self, id: &SkuId, executor: &mut dyn Executor)
        -> persistence_core::Result<bool>;
        /// 在原前置校验或调用方事务中检查分类引用是否存在。
        ///
        /// 引用存在时为 `true`，否则为 `false`。读取失败时返回仓储错误。
        ///
        /// 使用调用方执行器；实现不得替换。
        async fn category_exists(
            &self,
            id: &ProductCategoryId,
            executor: &mut dyn Executor,
        ) -> persistence_core::Result<bool>;
    }
}
/// 当前采购分配所消费的销售当前版本行事实。
pub mod purchase_order {
    use async_trait::async_trait;
    use erp_core::ids::SalesOrderId;
    use persistence_core::Executor;

    use crate::entity::purchase_order::CurrentSalesAllocationLine;
    /// 当前销售版本行读取；提供方须保持销售单不存在和无当前版本的原首错。
    #[async_trait]
    pub trait SalesAllocationPort: Send + Sync {
        /// 依次读取销售单、当前版本指针和当前版本行，复用调用方执行器。
        ///
        /// 返回当前版本行的稳定行与版本行身份。销售单不存在或缺少当前版本时按原首错返回；读取失败时返回对应错误。
        async fn current_lines(
            &self,
            id: &SalesOrderId,
            executor: &mut dyn Executor,
        ) -> crate::Result<Vec<CurrentSalesAllocationLine>>;
    }
}

pub use data_scope::{
    FailClosedPurchaseDataScopePort, PurchaseDataScope, PurchaseDataScopePort, PurchaseResolvedScope,
};
