//! 供应链集合的唯一访问器和集合名。

/// 域 D25 `supplier_api` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as SupplierApiExt>::SUPPLIER_API_CONNECTIONS` 等值。
mod supplier_api {
    use mongodb::Database;

    use super::super::supplier_api::SupplierApiRepository;
    use crate::repository::owned::{
        BusinessCapabilityConfirmationRepository, SupplierApiCapabilityRepository,
        SupplierApiConnectionRepository, SupplierConnectionCommandReceiptRepository,
        SupplierHealthCheckRunRepository,
    };

    /// 域 D25 仓储访问器。
    pub trait SupplierApiExt {
        /// `supplier_api_connection` 集合名。
        const SUPPLIER_API_CONNECTIONS: &'static str = "supplier_api_connections";
        /// `supplier_api_capability` 集合名。
        const SUPPLIER_API_CAPABILITIES: &'static str = "supplier_api_capabilities";
        /// 追加式采购业务能力确认集合名。
        const SUPPLIER_API_BUSINESS_CONFIRMATIONS: &'static str =
            "supplier_api_business_capability_confirmations";
        /// 后台健康检查运行记录集合名。
        const SUPPLIER_API_HEALTH_CHECK_RUNS: &'static str = "supplier_api_health_check_runs";
        /// 连接治理命令幂等回执集合名。
        const SUPPLIER_API_COMMAND_RECEIPTS: &'static str = "supplier_api_connection_command_receipts";

        /// 用当前数据库打开 `supplier_api_connection` 集合仓储。
        /// 返回 `SupplierApiConnectionRepository<'_>`。
        fn supplier_api_connections(&self) -> SupplierApiConnectionRepository<'_>;

        /// 用当前数据库打开 `supplier_api_capability` 集合仓储。
        /// 返回 `SupplierApiCapabilityRepository<'_>`。
        fn supplier_api_capabilities(&self) -> SupplierApiCapabilityRepository<'_>;

        /// 获取追加式采购业务能力确认集合。
        /// 返回当前数据库的业务能力确认仓储。
        fn supplier_api_business_confirmations(&self) -> BusinessCapabilityConfirmationRepository<'_>;

        /// 获取后台健康检查运行记录集合。
        /// 返回当前数据库的健康检查运行记录仓储。
        fn supplier_api_health_check_runs(&self) -> SupplierHealthCheckRunRepository<'_>;

        /// 获取连接治理命令幂等回执集合。
        /// 返回当前数据库的命令回执仓储。
        fn supplier_api_command_receipts(&self) -> SupplierConnectionCommandReceiptRepository<'_>;

        /// 获取承载跨集合事务写入的域专用仓储。
        /// 返回 `SupplierApiRepository` 实例。
        fn supplier_api(&self) -> SupplierApiRepository<'_>;
    }

    impl SupplierApiExt for Database {
        fn supplier_api_connections(&self) -> SupplierApiConnectionRepository<'_> {
            SupplierApiConnectionRepository::new(self, Self::SUPPLIER_API_CONNECTIONS)
        }

        fn supplier_api_capabilities(&self) -> SupplierApiCapabilityRepository<'_> {
            SupplierApiCapabilityRepository::new(self, Self::SUPPLIER_API_CAPABILITIES)
        }

        fn supplier_api_business_confirmations(&self) -> BusinessCapabilityConfirmationRepository<'_> {
            BusinessCapabilityConfirmationRepository::new(self, Self::SUPPLIER_API_BUSINESS_CONFIRMATIONS)
        }

        fn supplier_api_health_check_runs(&self) -> SupplierHealthCheckRunRepository<'_> {
            SupplierHealthCheckRunRepository::new(self, Self::SUPPLIER_API_HEALTH_CHECK_RUNS)
        }

        fn supplier_api_command_receipts(&self) -> SupplierConnectionCommandReceiptRepository<'_> {
            SupplierConnectionCommandReceiptRepository::new(self, Self::SUPPLIER_API_COMMAND_RECEIPTS)
        }

        fn supplier_api(&self) -> SupplierApiRepository<'_> {
            SupplierApiRepository::new(self)
        }
    }
}
pub use supplier_api::SupplierApiExt;
/// 域 D24 供应商供给仓储访问器。
mod supplier_offering {
    use mongodb::Database;

    use super::super::sku_delivery_coverage::SkuDeliveryCoverageStore;
    use super::super::supplier_offering::SupplierOfferingDomainRepository;
    use crate::repository::owned::{
        SupplierDeliveryTemplateRepository, SupplierOfferingAvailabilityRepository,
        SupplierOfferingCommandRepository, SupplierOfferingRepository, SupplierOfferingRevisionRepository,
    };

    /// 供应商供给仓储访问器。
    pub trait SupplierOfferingExt: Sized {
        /// 供给稳定身份集合。
        const SUPPLIER_OFFERINGS: &'static str = "supplier_offerings";
        /// 供给商业条款修订集合。
        const SUPPLIER_OFFERING_REVISIONS: &'static str = "supplier_offering_revisions";
        /// 实时可供投影集合。
        const SUPPLIER_OFFERING_AVAILABILITIES: &'static str = "supplier_offering_availabilities";
        /// 供给幂等命令集合。
        const SUPPLIER_OFFERING_COMMANDS: &'static str = "supplier_offering_commands";
        /// `supplier_delivery_template` 集合名。
        const SUPPLIER_DELIVERY_TEMPLATES: &'static str = "supplier_delivery_templates";
        /// SKU 配送覆盖投影集合。
        const SKU_DELIVERY_COVERAGES: &'static str = "sku_delivery_coverages";
        /// SKU 配送覆盖刷新进度集合。
        const SKU_DELIVERY_COVERAGE_STATE: &'static str = "sku_delivery_coverage_state";

        /// 获取供给稳定身份集合。
        /// 返回通用供给仓储。
        fn supplier_offerings(&self) -> SupplierOfferingRepository<'_>;

        /// 获取供给商业条款修订集合。
        /// 返回通用修订仓储。
        fn supplier_offering_revisions(&self) -> SupplierOfferingRevisionRepository<'_>;

        /// 获取实时可供投影集合。
        /// 返回通用可供投影仓储。
        fn supplier_offering_availabilities(&self) -> SupplierOfferingAvailabilityRepository<'_>;

        /// 获取供给写命令去重集合。
        /// 返回通用命令仓储。
        fn supplier_offering_commands(&self) -> SupplierOfferingCommandRepository<'_>;

        /// 获取供给跨集合事务仓储。
        /// 返回供给聚合仓储。
        fn supplier_offering_repository(&self) -> SupplierOfferingDomainRepository<'_>;

        /// 用当前数据库打开 `supplier_delivery_template` 集合仓储。
        /// 返回配送模板仓储。
        fn supplier_delivery_templates(&self) -> SupplierDeliveryTemplateRepository<'_>;

        /// 获取 SKU 配送覆盖投影访问器。
        /// 返回覆盖访问器。
        fn sku_delivery_coverages(&self) -> SkuDeliveryCoverageStore<'_>;
    }

    impl SupplierOfferingExt for Database {
        fn supplier_offerings(&self) -> SupplierOfferingRepository<'_> {
            SupplierOfferingRepository::new(self, Self::SUPPLIER_OFFERINGS)
        }

        fn supplier_offering_revisions(&self) -> SupplierOfferingRevisionRepository<'_> {
            SupplierOfferingRevisionRepository::new(self, Self::SUPPLIER_OFFERING_REVISIONS)
        }

        fn supplier_offering_availabilities(&self) -> SupplierOfferingAvailabilityRepository<'_> {
            SupplierOfferingAvailabilityRepository::new(self, Self::SUPPLIER_OFFERING_AVAILABILITIES)
        }

        fn supplier_offering_commands(&self) -> SupplierOfferingCommandRepository<'_> {
            SupplierOfferingCommandRepository::new(self, Self::SUPPLIER_OFFERING_COMMANDS)
        }

        fn supplier_offering_repository(&self) -> SupplierOfferingDomainRepository<'_> {
            SupplierOfferingDomainRepository::new(self)
        }

        fn supplier_delivery_templates(&self) -> SupplierDeliveryTemplateRepository<'_> {
            SupplierDeliveryTemplateRepository::new(self, Self::SUPPLIER_DELIVERY_TEMPLATES)
        }

        fn sku_delivery_coverages(&self) -> SkuDeliveryCoverageStore<'_> {
            SkuDeliveryCoverageStore::new(self)
        }
    }
}
pub use supplier_offering::SupplierOfferingExt;
/// 域 D32 `supplier_fulfillment` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as SupplierFulfillmentExt>::SUPPLIER_FULFILLMENT_ORDERS` 等值。
mod supplier_fulfillment {
    use mongodb::Database;

    use super::super::supplier_fulfillment::SupplierFulfillmentRepository;
    use crate::repository::owned::{
        SupplierFulfillmentItemRepository, SupplierFulfillmentOrderRepository,
        SupplierOrderActionLineRepository, SupplierOrderActionRepository,
        SupplierOrderStatusHistoryRepository, SupplierRefundAllocationRepository,
        SupplierRefundFactRepository,
    };

    /// 域 D32 仓储访问器。
    pub trait SupplierFulfillmentExt {
        /// `supplier_fulfillment_order` 集合名。
        const SUPPLIER_FULFILLMENT_ORDERS: &'static str = "supplier_fulfillment_orders";
        /// `supplier_fulfillment_item` 集合名。
        const SUPPLIER_FULFILLMENT_ITEMS: &'static str = "supplier_fulfillment_items";
        /// `supplier_order_action` 集合名。
        const SUPPLIER_ORDER_ACTIONS: &'static str = "supplier_order_actions";
        /// `supplier_order_action_line` 集合名。
        const SUPPLIER_ORDER_ACTION_LINES: &'static str = "supplier_order_action_lines";
        /// `supplier_order_status_history` 集合名。
        const SUPPLIER_ORDER_STATUS_HISTORIES: &'static str = "supplier_order_status_histories";
        /// `supplier_refund_fact` 集合名。
        const SUPPLIER_REFUND_FACTS: &'static str = "supplier_refund_facts";
        /// `supplier_refund_allocation` 集合名。
        const SUPPLIER_REFUND_ALLOCATIONS: &'static str = "supplier_refund_allocations";

        /// 用当前数据库打开 `supplier_fulfillment_order` 集合仓储。
        /// 返回 `SupplierFulfillmentOrderRepository<'_>`。
        fn supplier_fulfillment_orders(&self) -> SupplierFulfillmentOrderRepository<'_>;

        /// 用当前数据库打开 `supplier_fulfillment_item` 集合仓储。
        /// 返回 `SupplierFulfillmentItemRepository<'_>`。
        fn supplier_fulfillment_items(&self) -> SupplierFulfillmentItemRepository<'_>;

        /// 用当前数据库打开 `supplier_order_action` 集合仓储。
        /// 返回 `SupplierOrderActionRepository<'_>`。
        fn supplier_order_actions(&self) -> SupplierOrderActionRepository<'_>;

        /// 用当前数据库打开 `supplier_order_action_line` 集合仓储。
        /// 返回 `SupplierOrderActionLineRepository<'_>`。
        fn supplier_order_action_lines(&self) -> SupplierOrderActionLineRepository<'_>;

        /// 用当前数据库打开 `supplier_order_status_history` 集合仓储。
        /// 返回 `SupplierOrderStatusHistoryRepository<'_>`。
        fn supplier_order_status_histories(&self) -> SupplierOrderStatusHistoryRepository<'_>;

        /// 用当前数据库打开 `supplier_refund_fact` 集合仓储。
        /// 返回 `SupplierRefundFactRepository<'_>`。
        fn supplier_refund_facts(&self) -> SupplierRefundFactRepository<'_>;

        /// 用当前数据库打开 `supplier_refund_allocation` 集合仓储。
        /// 返回 `SupplierRefundAllocationRepository<'_>`。
        fn supplier_refund_allocations(&self) -> SupplierRefundAllocationRepository<'_>;

        /// 获取承载跨集合事务写入的域专用仓储。
        /// 返回 `SupplierFulfillmentRepository` 实例。
        fn supplier_fulfillment(&self) -> SupplierFulfillmentRepository<'_>;
    }

    impl SupplierFulfillmentExt for Database {
        fn supplier_fulfillment_orders(&self) -> SupplierFulfillmentOrderRepository<'_> {
            SupplierFulfillmentOrderRepository::new(self, Self::SUPPLIER_FULFILLMENT_ORDERS)
        }

        fn supplier_fulfillment_items(&self) -> SupplierFulfillmentItemRepository<'_> {
            SupplierFulfillmentItemRepository::new(self, Self::SUPPLIER_FULFILLMENT_ITEMS)
        }

        fn supplier_order_actions(&self) -> SupplierOrderActionRepository<'_> {
            SupplierOrderActionRepository::new(self, Self::SUPPLIER_ORDER_ACTIONS)
        }

        fn supplier_order_action_lines(&self) -> SupplierOrderActionLineRepository<'_> {
            SupplierOrderActionLineRepository::new(self, Self::SUPPLIER_ORDER_ACTION_LINES)
        }

        fn supplier_order_status_histories(&self) -> SupplierOrderStatusHistoryRepository<'_> {
            SupplierOrderStatusHistoryRepository::new(self, Self::SUPPLIER_ORDER_STATUS_HISTORIES)
        }

        fn supplier_refund_facts(&self) -> SupplierRefundFactRepository<'_> {
            SupplierRefundFactRepository::new(self, Self::SUPPLIER_REFUND_FACTS)
        }

        fn supplier_refund_allocations(&self) -> SupplierRefundAllocationRepository<'_> {
            SupplierRefundAllocationRepository::new(self, Self::SUPPLIER_REFUND_ALLOCATIONS)
        }

        fn supplier_fulfillment(&self) -> SupplierFulfillmentRepository<'_> {
            SupplierFulfillmentRepository::new(self)
        }
    }
}
pub use supplier_fulfillment::SupplierFulfillmentExt;
/// 域 D33 `supplier_settlement` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as SupplierSettlementExt>::SUPPLIER_SETTLEMENT_STATEMENTS` 等值。
mod supplier_settlement {
    use mongodb::Database;

    use super::super::supplier_settlement::SupplierSettlementRepository;
    use crate::repository::owned::{
        SupplierSettlementDifferenceEvidenceRepository, SupplierSettlementDifferenceRepository,
        SupplierSettlementItemRepository, SupplierSettlementSourceEvidenceRepository,
        SupplierSettlementStatementRepository,
    };

    /// 域 D33 仓储访问器。
    pub trait SupplierSettlementExt {
        /// `supplier_settlement_statement` 集合名。
        const SUPPLIER_SETTLEMENT_STATEMENTS: &'static str = "supplier_settlement_statements";
        /// `supplier_settlement_item` 集合名。
        const SUPPLIER_SETTLEMENT_ITEMS: &'static str = "supplier_settlement_items";
        /// `supplier_settlement_difference` 集合名。
        const SUPPLIER_SETTLEMENT_DIFFERENCES: &'static str = "supplier_settlement_differences";
        /// `supplier_settlement_source_evidence` 集合名。
        const SUPPLIER_SETTLEMENT_SOURCE_EVIDENCE: &'static str = "supplier_settlement_source_evidence";
        /// `supplier_settlement_difference_evidence` 集合名。
        const SUPPLIER_SETTLEMENT_DIFFERENCE_EVIDENCE: &'static str =
            "supplier_settlement_difference_evidence";

        /// 用当前数据库打开 `supplier_settlement_statement` 集合仓储。
        /// 返回 `SupplierSettlementStatementRepository<'_>`。
        fn supplier_settlement_statements(&self) -> SupplierSettlementStatementRepository<'_>;

        /// 用当前数据库打开 `supplier_settlement_item` 集合仓储。
        /// 返回 `SupplierSettlementItemRepository<'_>`。
        fn supplier_settlement_items(&self) -> SupplierSettlementItemRepository<'_>;

        /// 用当前数据库打开 `supplier_settlement_difference` 集合仓储。
        /// 返回 `SupplierSettlementDifferenceRepository<'_>`。
        fn supplier_settlement_differences(&self) -> SupplierSettlementDifferenceRepository<'_>;

        /// 获取不可变结算来源证据批次 Repository。
        /// 返回当前数据库的来源证据仓储。
        fn supplier_settlement_source_evidence(&self) -> SupplierSettlementSourceEvidenceRepository<'_>;

        /// 获取不可变结算差异补证 Repository。
        /// 返回当前数据库的差异补证仓储。
        fn supplier_settlement_difference_evidence(
            &self,
        ) -> SupplierSettlementDifferenceEvidenceRepository<'_>;

        /// 获取承载跨集合事务写入的域专用仓储。
        /// 返回 `SupplierSettlementRepository` 实例。
        fn supplier_settlement(&self) -> SupplierSettlementRepository<'_>;
    }

    impl SupplierSettlementExt for Database {
        fn supplier_settlement_statements(&self) -> SupplierSettlementStatementRepository<'_> {
            SupplierSettlementStatementRepository::new(self, Self::SUPPLIER_SETTLEMENT_STATEMENTS)
        }

        fn supplier_settlement_items(&self) -> SupplierSettlementItemRepository<'_> {
            SupplierSettlementItemRepository::new(self, Self::SUPPLIER_SETTLEMENT_ITEMS)
        }

        fn supplier_settlement_differences(&self) -> SupplierSettlementDifferenceRepository<'_> {
            SupplierSettlementDifferenceRepository::new(self, Self::SUPPLIER_SETTLEMENT_DIFFERENCES)
        }

        fn supplier_settlement_source_evidence(&self) -> SupplierSettlementSourceEvidenceRepository<'_> {
            SupplierSettlementSourceEvidenceRepository::new(self, Self::SUPPLIER_SETTLEMENT_SOURCE_EVIDENCE)
        }

        fn supplier_settlement_difference_evidence(
            &self,
        ) -> SupplierSettlementDifferenceEvidenceRepository<'_> {
            SupplierSettlementDifferenceEvidenceRepository::new(
                self,
                Self::SUPPLIER_SETTLEMENT_DIFFERENCE_EVIDENCE,
            )
        }

        fn supplier_settlement(&self) -> SupplierSettlementRepository<'_> {
            SupplierSettlementRepository::new(self)
        }
    }
}
pub use supplier_settlement::SupplierSettlementExt;
