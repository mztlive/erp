//! 供应商外部协议与 HTTP、Worker 共享的流程装配。

use std::sync::Arc;

use erp_app::{Application, ConnectorMode, ExternalConnectorReadiness};
use erp_approval_runtime::supplier_catalog::{catalog_services, scoped_catalog_service};
use erp_connector_dangaoshushu::DangaoshushuRuntime;
use erp_supplier_orders::supplier_credentials::authorization::JdVopAuthorizationTasks;
use erp_supplier_orders::supplier_deposits::{SupplierDepositFundsAdapter, SupplierFundsInvestigationWorker};
use erp_supplier_orders::supplier_messages::SupplierMessageWorker;
use erp_supply::connector_registry::SupplierConnectorRegistry;
use erp_supply::ports::supplier_api_gateway::SupplierApiGateway;
use erp_supply::ports::supplier_gateway::SupplierGateway;
use erp_supply::ports::supplier_reference_registry::{
    SupplierReferenceRegistry, UnavailableSupplierReferenceRegistry,
};
use erp_supply::service::supplier_fulfillment::SupplierFulfillmentService;

use crate::supplier_api::UnavailableSupplierApiGateway;
use crate::supplier_fulfillment_gateway::UnavailableSupplierGateway;

mod errors;
mod supplier_api;
mod supplier_connectors;
mod supplier_fulfillment_gateway;
mod supplier_media;
mod supplier_operations;

pub mod supplier_failure;
pub use supplier_connectors::JdVopCredentialMaintenance;
pub use supplier_operations::supplier_payment_tasks;

/// 启动组合根初始化的供应商协议端口与连接器注册表。
#[derive(Clone)]
pub struct SupplierWiring {
    supplier_api: Arc<dyn SupplierApiGateway>,
    supplier_reference_registry: Arc<dyn SupplierReferenceRegistry>,
    supplier_fulfillment: Arc<dyn SupplierGateway>,
    readiness: ExternalConnectorReadiness,
    dangaoshushu: Option<Arc<DangaoshushuRuntime>>,
    order_connectors: Option<Arc<SupplierConnectorRegistry>>,
    jd_vop_credentials: Option<Arc<JdVopCredentialMaintenance>>,
    jd_vop_authorization: Arc<JdVopAuthorizationTasks>,
}

impl SupplierWiring {
    /// 将显式提供的外部端口及就绪状态注入组合根，生产连接器与单测替身使用同一入口。
    pub fn configured(
        supplier_api: Arc<dyn SupplierApiGateway>,
        supplier_reference_registry: Arc<dyn SupplierReferenceRegistry>,
        supplier_fulfillment: Arc<dyn SupplierGateway>,
    ) -> Self {
        Self {
            supplier_api,
            supplier_reference_registry,
            supplier_fulfillment,
            readiness: ExternalConnectorReadiness {
                supplier_api: ConnectorMode::Configured,
                supplier_reference_registry: ConnectorMode::Configured,
                supplier_fulfillment: ConnectorMode::Configured,
            },
            dangaoshushu: None,
            order_connectors: None,
            jd_vop_credentials: None,
            jd_vop_authorization: Arc::new(JdVopAuthorizationTasks::default()),
        }
    }

    /// 读取启动装配状态，供进程就绪探针使用。
    pub const fn readiness(&self) -> ExternalConnectorReadiness {
        self.readiness
    }

    /// 读取启动时装配的蛋糕叔叔协议连接。
    pub fn dangaoshushu_runtime(&self) -> Option<Arc<DangaoshushuRuntime>> {
        self.dangaoshushu.clone()
    }

    /// 采用进程共享资源为供应商入口构造业务流程。
    pub fn services<'a>(&'a self, application: &'a Application) -> SupplierServices<'a> {
        SupplierServices { wiring: self, application }
    }

    /// 为接入真实协议前的部署提供失败关闭端口，不把未配置的外部能力报告为可用。
    pub fn fail_closed() -> Self {
        Self {
            supplier_api: Arc::new(UnavailableSupplierApiGateway),
            supplier_reference_registry: Arc::new(UnavailableSupplierReferenceRegistry),
            supplier_fulfillment: Arc::new(UnavailableSupplierGateway),
            readiness: ExternalConnectorReadiness::FAIL_CLOSED,
            dangaoshushu: None,
            order_connectors: None,
            jd_vop_credentials: None,
            jd_vop_authorization: Arc::new(JdVopAuthorizationTasks::default()),
        }
    }
}

/// 供应商流程工厂借用固定协议注册表和进程共享资源。
pub struct SupplierServices<'a> {
    wiring: &'a SupplierWiring,
    application: &'a Application,
}

impl SupplierServices<'_> {
    /// 为供应商连接治理命令装配共享授权、商品服务、连接引用注册和外部网关。
    pub fn supplier_api_governance_process(
        &self,
    ) -> erp_supplier_catalog::supply_governance::SupplierApiGovernanceProcess {
        erp_supplier_catalog::supply_governance::SupplierApiGovernanceProcess::new(
            self.application.db(),
            self.application.authorization(),
            catalog_services(
                self.application.db(),
                self.application.rbac(),
                self.application.authorization(),
            ),
        )
        .with_reference_registry(Arc::clone(&self.wiring.supplier_reference_registry))
        .with_gateway(Arc::clone(&self.wiring.supplier_api))
    }

    /// 为供应商连接详情装配带授权的读模型；引用解析和能力投影使用同一批运行时连接器。
    pub fn supplier_api_read_service(
        &self,
    ) -> erp_read_supplier::supplier_center::supplier_api::SupplierApiReadService {
        erp_read_supplier::supplier_center::supplier_api::SupplierApiReadService::new(
            self.application.db(),
            self.application.authorization(),
        )
        .with_reference_registry(Arc::clone(&self.wiring.supplier_reference_registry))
        .with_gateway(Arc::clone(&self.wiring.supplier_api))
    }

    /// 为供应商连接执行装配网关、商品事实及共享授权；调用方通过此流程分开登记意图和发起外部调用。
    pub fn supplier_connection_execution_process(
        &self,
    ) -> erp_supplier_catalog::supplier_connection_execution::SupplierConnectionExecutionProcess {
        erp_supplier_catalog::supplier_connection_execution::SupplierConnectionExecutionProcess::new(
            self.application.db(),
            Arc::clone(&self.wiring.supplier_api),
            scoped_catalog_service(self.application.db(), self.application.authorization()),
            self.application.authorization(),
        )
    }

    /// 返回正式采购的真实供应商 API 分步执行入口。
    /// 已配置协议返回流程，未配置返回 None。
    pub fn supplier_api_order_process(
        &self,
    ) -> Option<erp_supplier_orders::supplier_api_orders::SupplierApiOrderProcess> {
        self.wiring.order_connectors.as_ref().map(|runtime| {
            erp_supplier_orders::supplier_api_orders::SupplierApiOrderProcess::new(
                self.application.db(),
                Arc::clone(runtime),
                self.application.sensitive_data(),
                Arc::new(SupplierDepositFundsAdapter::new(self.application.db())),
                self.application.authorization(),
            )
        })
    }

    /// 装配统一退款与结算处理器。
    /// 已配置运行时返回处理器。
    pub fn supplier_after_sales_process(
        &self,
    ) -> Option<erp_supplier_orders::supplier_after_sales::SupplierAfterSalesProcess> {
        self.wiring.order_connectors.as_ref().map(|runtime| {
            erp_supplier_orders::supplier_after_sales::SupplierAfterSalesProcess::new(
                self.application.db(),
                Arc::clone(runtime),
            )
        })
    }

    /// 返回供应商订单的真实协议补查与履约应用入口。
    /// 已配置协议返回流程，未配置返回 None。
    pub fn supplier_order_tracking_process(
        &self,
    ) -> Option<erp_supplier_orders::supplier_order_tracking::SupplierOrderTrackingProcess> {
        self.wiring.order_connectors.as_ref().map(|runtime| {
            erp_supplier_orders::supplier_order_tracking::SupplierOrderTrackingProcess::new(
                self.application.db(),
                Arc::clone(runtime),
                self.application.authorization(),
            )
        })
    }

    /// 返回按账号独立领取的供应商资金调查入口。
    /// 无；账号、真实资金来源及处理权限来自服务端绑定。
    /// 已登记协议时返回共享调查器；缺失实际资金能力的连接不会发起请求。
    pub fn supplier_funds_worker(&self) -> Option<Arc<SupplierFundsInvestigationWorker>> {
        self.wiring.order_connectors.as_ref().map(|registry| {
            Arc::new(SupplierFundsInvestigationWorker::new(
                self.application.db(),
                registry.clone(),
                supplier_payment_tasks(self.application),
            ))
        })
    }

    /// 返回拉取消息调度入口；只按实际消息能力领取账号，不推导回调身份。
    /// 已注册协议返回调度器；未配置时返回 None。
    pub fn supplier_message_worker(&self) -> Option<SupplierMessageWorker> {
        self.wiring.order_connectors.as_ref().map(|registry| {
            SupplierMessageWorker::new(
                self.application.db(),
                registry.clone(),
                self.application.sensitive_data().as_ref().clone(),
                self.supplier_message_catalog(),
            )
        })
    }

    /// 为订单履约查询和持久化装配供应商履约领域服务；需要协议调用时走单独的执行入口。
    pub fn supplier_fulfillment_service(&self) -> SupplierFulfillmentService {
        erp_fulfillment_execution::wiring::scoped_fulfillment_service(
            self.application.db(),
            self.application.authorization(),
        )
        .with_registry(Arc::clone(&self.wiring.supplier_reference_registry))
    }

    /// 装配原网关、统一授权与异常处理事实的供应商履约流程。
    /// 保留任务事实端口和身份工厂的跨域执行入口。
    pub fn supplier_fulfillment_process(
        &self,
    ) -> erp_fulfillment_execution::supply_execution::SupplierFulfillmentProcess {
        erp_fulfillment_execution::supply_execution::SupplierFulfillmentProcess::new(
            self.application.db(),
            Arc::clone(&self.wiring.supplier_fulfillment),
            erp_fulfillment_execution::wiring::fulfillment_order_access(
                self.application.db(),
                self.application.authorization(),
            ),
            erp_fulfillment_execution::wiring::MongoFulfillmentExceptionHandlers::shared(
                self.application.db(),
            ),
            erp_fulfillment_execution::wiring::supplier_fulfillment_identity(
                self.application.db(),
                self.application.rbac(),
                self.application.authorization(),
            ),
        )
        .with_registry(Arc::clone(&self.wiring.supplier_reference_registry))
    }
}

#[cfg(test)]
mod dangaoshushu_composition_tests;
#[cfg(test)]
mod supplier_composition_tests;
