//! 共享资源与业务能力工厂；不持有 HTTP 状态，不启动后台循环。
use std::sync::Arc;

use config::{Config, SafeConfig};
use erp_connector_dangaoshushu::DangaoshushuRuntime;
use erp_contract::ContractTemplateService;
use erp_customer::CustomerAccess;
use erp_finance_posting::{FailClosedReturnFinance, ReturnFinancePort};
use erp_identity::{AuthorizationService, IdentityAuditPort, SharedRbacService};
use erp_integration::IntegrationAccess;
use erp_integration::ports::evidence::IntegrationEvidenceAuthority;
use erp_notification::NotificationService;
use erp_order_to_cash::sales_inquiry::SalesInquiryProcess;
use erp_party::SensitiveDataCodec;
use erp_read_approval::approval_subject::ApprovalUpgradeReadModel;
use erp_read_contract::contract_attachment::ContractAttachmentReadService;
use erp_read_customer::customer_center::profile::CustomerProfileReadService;
use erp_read_integration::integration_center::IntegrationCenterReadService;
use erp_read_supplier::supplier_center::SupplierFulfillmentListReadService;
use erp_supplier_catalog::integration_resolution::IntegrationResolutionProcess;
use erp_supplier_catalog::integration_resolution::evidence_adapter::MongoIntegrationEvidenceAuthority;
use erp_supplier_catalog::wiring::CatalogWorkItems;
use erp_supplier_orders::supplier_deposits::{SupplierDepositFundsAdapter, SupplierFundsInvestigationWorker};
use erp_supplier_orders::supplier_messages::SupplierMessageWorker;
use erp_supply::connector_registry::SupplierConnectorRegistry;
use erp_supply::ports::supplier_api_gateway::SupplierApiGateway;
use erp_supply::ports::supplier_gateway::SupplierGateway;
use erp_supply::ports::supplier_reference_registry::{
    SupplierReferenceRegistry, UnavailableSupplierReferenceRegistry,
};
use erp_supply::service::supplier_api::SupplierApiService;
use erp_supply::service::supplier_fulfillment::SupplierFulfillmentService;
use erp_support::{BulkJobService, FileAssetService, SourceRegistryService};
use erp_workflow::service::approval::execution::ApprovalRuntimeService;
use erp_workflow::{ApprovalDomainActionPort, ApprovalNotificationOutboxPort, WorkItemService};
use mongodb::Database;
use serde::Serialize;
use storage::S3Storage;
use tokio::sync::watch;

use super::authorization::resource_grants::ResourceGrantRuntime;
use super::notification::ApprovalNotifications;
use crate::wiring::approval_actions::{ApprovalActionSource, FailClosedApprovalActions};
use crate::wiring::supplier_api::UnavailableSupplierApiGateway;
use crate::wiring::supplier_fulfillment_gateway::UnavailableSupplierGateway;
use crate::wiring::workflow::{WorkflowAuth, work_item_service, workflow_audit, workflow_auth};
use crate::wiring::{contract_access, contract_template_service};

mod demo_data;
mod supplier_connectors;
mod supplier_media;
pub use supplier_connectors::JdVopCredentialMaintenance;

/// 外部连接器装配模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectorMode {
    /// 组合根已注入可用实现。
    Configured,
    /// 组合根注入失败关闭实现，任何外部写均不得伪造成功。
    FailClosed,
}

/// 外部连接器 readiness 视图。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ExternalConnectorReadiness {
    pub supplier_api: ConnectorMode,
    pub supplier_reference_registry: ConnectorMode,
    pub supplier_fulfillment: ConnectorMode,
}

impl ExternalConnectorReadiness {
    /// 供 API 就绪探针判定是否全部必需的外部端口均已配置；配置就绪不是外部调用成功的证明。
    pub const fn is_ready(self) -> bool {
        matches!(self.supplier_api, ConnectorMode::Configured)
            && matches!(self.supplier_reference_registry, ConnectorMode::Configured)
            && matches!(self.supplier_fulfillment, ConnectorMode::Configured)
    }
}

/// 启动组合根注入的外部连接器集合。
#[derive(Clone)]
pub struct ExternalConnectorPorts {
    supplier_api: Arc<dyn SupplierApiGateway>,
    supplier_reference_registry: Arc<dyn SupplierReferenceRegistry>,
    supplier_fulfillment: Arc<dyn SupplierGateway>,
    readiness: ExternalConnectorReadiness,
    dangaoshushu: Option<Arc<DangaoshushuRuntime>>,
    order_connectors: Option<Arc<SupplierConnectorRegistry>>,
    jd_vop_credentials: Option<Arc<JdVopCredentialMaintenance>>,
}

impl ExternalConnectorPorts {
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
        }
    }

    /// 为接入真实协议前的部署提供失败关闭端口，不把未配置的外部能力报告为可用。
    pub fn fail_closed() -> Self {
        Self {
            supplier_api: Arc::new(UnavailableSupplierApiGateway),
            supplier_reference_registry: Arc::new(UnavailableSupplierReferenceRegistry),
            supplier_fulfillment: Arc::new(UnavailableSupplierGateway),
            readiness: ExternalConnectorReadiness {
                supplier_api: ConnectorMode::FailClosed,
                supplier_reference_registry: ConnectorMode::FailClosed,
                supplier_fulfillment: ConnectorMode::FailClosed,
            },
            dangaoshushu: None,
            order_connectors: None,
            jd_vop_credentials: None,
        }
    }
}

#[derive(Clone)]
pub struct Application {
    db: Database,
    config: SafeConfig,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
    resource_grants: ResourceGrantRuntime,
    storage: Arc<S3Storage>,
    sensitive_data: Arc<SensitiveDataCodec>,
    approval_runtime_service: Arc<ApprovalRuntimeService<WorkflowAuth>>,
    approval_outbox: Arc<ApprovalNotificationOutboxPort>,
    notifications: NotificationService,
    external_connectors: ExternalConnectorPorts,
    integration_evidence: Arc<dyn IntegrationEvidenceAuthority>,
    catalog_supply_query: Arc<dyn erp_catalog::ports::supply::CatalogSupplyQueryPort>,
    return_finance: Arc<dyn ReturnFinancePort>,
}

impl Application {
    pub fn procurement_coverage(&self) -> Arc<dyn erp_procurement::ports::coverage::ProcurementCoveragePort> {
        erp_procure_to_pay::coverage::DatabaseCoverageSource::shared(&self.db)
    }

    pub fn sales_order_read(&self) -> erp_read_sales_order::sales_center::order::SalesOrderReadService {
        let db = self.db();
        let coverage = self.procurement_coverage();
        erp_read_sales_order::sales_center::order::SalesOrderReadService::new(
            db,
            self.authorization(),
            coverage,
        )
    }

    pub fn sales_change_read(&self) -> erp_read_sales_order::sales_center::review::SalesChangeReadService {
        let db = self.db();
        let coverage = self.procurement_coverage();
        erp_read_sales_order::sales_center::review::SalesChangeReadService::new(
            db,
            self.authorization(),
            coverage,
        )
    }

    /// 返回进程共享的统一授权服务。
    /// 进程启动时通过完整绑定校验构造的 `Arc<AuthorizationService>`。
    pub fn authorization(&self) -> Arc<AuthorizationService> {
        Arc::clone(&self.authorization)
    }

    /// 返回启动时装配的记录授权运行时，供管理、单轮消费、对账及回填使用。
    pub fn resource_grants(&self) -> ResourceGrantRuntime {
        self.resource_grants.clone()
    }

    /// 返回启动时装配的蛋糕叔叔连接，缺省配置保持关闭。
    /// 已配置协议运行时，或 None。
    pub fn dangaoshushu_runtime(&self) -> Option<Arc<DangaoshushuRuntime>> {
        self.external_connectors.dangaoshushu.clone()
    }
    /// 用失败关闭的外部连接器、审批动作和退货财务端口创建组合根。
    /// 正式进程启动时通过 `new_with_connectors` 注入实际实现。
    pub fn new(db: Database, config: SafeConfig, storage: S3Storage) -> Self {
        Self::new_with_connectors(
            db,
            config,
            storage,
            ExternalConnectorPorts::fail_closed(),
            &FailClosedApprovalActions,
            Arc::new(FailClosedReturnFinance),
        )
    }

    /// 在进程启动时用选定的外部连接器和共享基础资源装配应用，API 与 Worker 从同一组合根获取业务端口。
    pub fn new_with_connectors(
        db: Database,
        config: SafeConfig,
        storage: S3Storage,
        external_connectors: ExternalConnectorPorts,
        approval_actions: &dyn ApprovalActionSource,
        return_finance: Arc<dyn ReturnFinancePort>,
    ) -> Self {
        let sensitive_data =
            Arc::new(SensitiveDataCodec::from_secret(config.snapshot().app.secret.as_bytes()));
        let rbac = crate::wiring::identity::shared_rbac_service(db.clone());
        let authorization = crate::wiring::authorization::build(db.clone(), Arc::clone(&rbac))
            .expect("完整统一授权实现绑定必须有效");
        let resource_grants = ResourceGrantRuntime::new(db.clone(), Arc::clone(&authorization));
        let approval_action_port: Arc<dyn ApprovalDomainActionPort> =
            approval_actions.build(db.clone(), Arc::clone(&rbac), Arc::clone(&authorization));
        let approval_runtime_service = Arc::new(ApprovalRuntimeService::with_ports(
            db.clone(),
            rbac.clone(),
            Arc::clone(&authorization),
            workflow_auth(db.clone(), Arc::clone(&rbac), Arc::clone(&authorization)),
            approval_action_port,
            Arc::new(ApprovalUpgradeReadModel::new(db.clone())),
            workflow_audit(db.clone()),
        ));
        let notifications = NotificationService::new(db.clone(), Default::default());
        let approval_outbox = Arc::new(ApprovalNotificationOutboxPort::with_sender(
            db.clone(),
            Arc::new(ApprovalNotifications::new(notifications.clone())),
        ));
        let integration_evidence: Arc<dyn IntegrationEvidenceAuthority> =
            Arc::new(MongoIntegrationEvidenceAuthority::new(db.clone()));
        let catalog_supply_query: Arc<dyn erp_catalog::ports::supply::CatalogSupplyQueryPort> =
            Arc::new(crate::wiring::catalog_supply_query::MongoCatalogSupplyQuery::new(db.clone()));
        Self {
            db,
            config,
            rbac,
            authorization,
            resource_grants,
            storage: Arc::new(storage),
            sensitive_data,
            approval_runtime_service,
            approval_outbox,
            notifications,
            external_connectors,
            integration_evidence,
            catalog_supply_query,
            return_finance,
        }
    }

    /// 启动时注入的退货财务同步。付款和红票命令沿用这一实例。
    pub fn return_finance(&self) -> Arc<dyn ReturnFinancePort> {
        Arc::clone(&self.return_finance)
    }

    /// 获取统一通知入口；首期未配置站外渠道。
    /// 使用应用共享数据库的通知服务。
    pub fn notifications(&self) -> NotificationService {
        self.notifications.clone()
    }

    /// 订阅配置变更通知。
    /// 返回配置变更的接收器。
    pub fn subscribe_config(&self) -> watch::Receiver<Config> {
        self.config.subscribe()
    }

    /// 获取当前配置快照。
    /// 返回当前不可变配置副本。
    pub fn config_snapshot(&self) -> Config {
        self.config.snapshot()
    }

    /// 返回数据库实例的克隆。
    pub fn db(&self) -> Database {
        self.db.clone()
    }

    /// 返回共享 Casbin RBAC 服务。
    /// 返回共享 RBAC 服务。
    pub fn rbac(&self) -> SharedRbacService {
        Arc::clone(&self.rbac)
    }

    /// 返回身份域使用的共享审计端口，供认证与账号用例在同一事务写入业务审计。
    pub fn identity_audit(&self) -> Arc<dyn IdentityAuditPort> {
        erp_audit::identity_audit(self.db())
    }

    /// 装配询价命令及当前授权依赖。
    /// 返回共享业务库与当前权限服务的询价流程。
    pub fn sales_inquiry_process(&self) -> SalesInquiryProcess {
        SalesInquiryProcess::new(
            self.db(),
            self.authorization(),
            crate::wiring::sales::sales_services(self.db(), self.rbac(), self.authorization()),
        )
    }

    /// 为文件资产登记与读取装配共享授权、审计及关联业务单据的适配器。
    pub fn file_asset_service(&self) -> FileAssetService {
        FileAssetService::new(
            self.db(),
            crate::wiring::support_audit::MongoSupportAudit::shared(self.db()),
            crate::wiring::support_documents::MongoBusinessDocument::shared(self.db()),
            self.authorization(),
        )
    }

    /// 装配带统一后台任务授权、审计和业务单据事实的批量任务服务。
    /// 使用应用共享身份设施的任务服务。
    /// 不执行 I/O；固定授权目录非法时启动失败。
    pub fn bulk_job_service(&self) -> BulkJobService {
        BulkJobService::new(
            self.db(),
            crate::wiring::support_audit::MongoSupportAudit::shared(self.db()),
            crate::wiring::support_documents::MongoBusinessDocument::shared(self.db()),
            self.authorization(),
        )
    }

    /// 为登记和读取业务来源装配支持域服务，注入进程共享授权及审计端口。
    pub fn source_registry_service(&self) -> SourceRegistryService {
        SourceRegistryService::new(
            self.db(),
            crate::wiring::support_audit::MongoSupportAudit::shared(self.db()),
            self.authorization(),
        )
    }

    /// 取出进程启动时装配的共享审批运行时，供 HTTP 及业务编排复用；未切换到该运行时的类型仍须拒绝执行。
    pub fn approval_runtime_service(&self) -> Arc<ApprovalRuntimeService<WorkflowAuth>> {
        Arc::clone(&self.approval_runtime_service)
    }

    /// 取出共享审批通知 outbox 端口，供调用方使用工作流合同而非直接访问审批仓储。
    pub fn approval_outbox_port(&self) -> Arc<ApprovalNotificationOutboxPort> {
        Arc::clone(&self.approval_outbox)
    }

    /// 装配共享权威证据与本域统一授权的集成治理命令。
    /// 保留独立任务身份工厂的集成治理流程。
    pub fn integration_resolution(&self) -> IntegrationResolutionProcess {
        let work_items = integration_work_items(self.db(), self.rbac(), self.authorization());
        IntegrationResolutionProcess::new(
            self.db(),
            Arc::clone(&self.integration_evidence),
            IntegrationAccess::new(self.db(), self.authorization()),
            self.authorization(),
            Arc::new(move || -> Arc<dyn CatalogWorkItems> { Arc::new(work_items()) }),
        )
    }

    /// 装配共享权威证据与本域统一授权的集成详情读取。
    /// 在原读取阶段执行授权与复验的集成读取服务。
    pub fn integration_center(&self) -> IntegrationCenterReadService {
        IntegrationCenterReadService::new(
            self.db(),
            Arc::clone(&self.integration_evidence),
            Arc::new(crate::wiring::workflow::MongoIntegrationLabels(self.db())),
            IntegrationAccess::new(self.db(), self.authorization()),
        )
    }

    /// 为供应商连接与 API 事实提供本域服务；外部执行和跨域治理使用独立 Process。
    pub fn supplier_api_service(&self) -> SupplierApiService {
        SupplierApiService::new(self.db())
    }

    /// 为供应商连接治理命令装配共享授权、商品服务、连接引用注册和外部网关。
    pub fn supplier_api_governance_process(
        &self,
    ) -> erp_supplier_catalog::supply_governance::SupplierApiGovernanceProcess {
        erp_supplier_catalog::supply_governance::SupplierApiGovernanceProcess::new(
            self.db(),
            self.authorization(),
            crate::wiring::catalog_services(self.db(), self.rbac(), self.authorization()),
        )
        .with_reference_registry(Arc::clone(&self.external_connectors.supplier_reference_registry))
        .with_gateway(Arc::clone(&self.external_connectors.supplier_api))
    }

    /// 为供应商连接详情装配带授权的读模型；引用解析和能力投影使用同一批运行时连接器。
    pub fn supplier_api_read_service(
        &self,
    ) -> erp_read_supplier::supplier_center::supplier_api::SupplierApiReadService {
        erp_read_supplier::supplier_center::supplier_api::SupplierApiReadService::new(
            self.db(),
            self.authorization(),
        )
        .with_reference_registry(Arc::clone(&self.external_connectors.supplier_reference_registry))
        .with_gateway(Arc::clone(&self.external_connectors.supplier_api))
    }

    /// 为需要任务授权事实的用例绑定工作流适配器；构造时不读取数据或进行授权判断。
    pub fn work_item_authorization(
        &self,
    ) -> crate::wiring::workflow::work_item_authorization::WorkItemAuthorizationAdapter {
        crate::wiring::workflow::work_item_authorization::WorkItemAuthorizationAdapter::new(
            self.db(),
            self.rbac(),
            self.authorization(),
        )
    }

    /// 商品列表和销售资格复用查询提供方与本域授权能力。
    /// 已装配商品统一授权的读取服务。
    pub fn catalog_center(&self) -> erp_read_catalog::catalog_center::CatalogCenterReadService {
        erp_read_catalog::catalog_center::CatalogCenterReadService::new(
            self.db(),
            Arc::clone(&self.catalog_supply_query),
            crate::wiring::catalog_access(self.db(), self.authorization()),
            erp_read_catalog::catalog_center::MongoProductProcurementOwners::shared(self.db()),
            self.authorization(),
        )
    }

    /// 为供应商连接执行装配网关、商品事实及共享授权；调用方通过此流程分开登记意图和发起外部调用。
    pub fn supplier_connection_execution_process(
        &self,
    ) -> erp_supplier_catalog::supplier_connection_execution::SupplierConnectionExecutionProcess {
        erp_supplier_catalog::supplier_connection_execution::SupplierConnectionExecutionProcess::new(
            self.db(),
            Arc::clone(&self.external_connectors.supplier_api),
            crate::wiring::scoped_catalog_service(self.db(), self.authorization()),
            self.authorization(),
        )
    }

    /// 返回正式采购的真实供应商 API 分步执行入口。
    /// 已配置协议返回流程，未配置返回 None。
    pub fn supplier_api_order_process(
        &self,
    ) -> Option<erp_supplier_orders::supplier_api_orders::SupplierApiOrderProcess> {
        self.external_connectors.order_connectors.as_ref().map(|runtime| {
            erp_supplier_orders::supplier_api_orders::SupplierApiOrderProcess::new(
                self.db(),
                Arc::clone(runtime),
                self.sensitive_data(),
                Arc::new(SupplierDepositFundsAdapter::new(self.db())),
                self.authorization(),
            )
        })
    }

    /// 装配统一退款与结算处理器。
    /// 已配置运行时返回处理器。
    pub fn supplier_after_sales_process(
        &self,
    ) -> Option<erp_supplier_orders::supplier_after_sales::SupplierAfterSalesProcess> {
        self.external_connectors.order_connectors.as_ref().map(|runtime| {
            erp_supplier_orders::supplier_after_sales::SupplierAfterSalesProcess::new(
                self.db(),
                Arc::clone(runtime),
            )
        })
    }

    /// 返回供应商订单的真实协议补查与履约应用入口。
    /// 已配置协议返回流程，未配置返回 None。
    pub fn supplier_order_tracking_process(
        &self,
    ) -> Option<erp_supplier_orders::supplier_order_tracking::SupplierOrderTrackingProcess> {
        self.external_connectors.order_connectors.as_ref().map(|runtime| {
            erp_supplier_orders::supplier_order_tracking::SupplierOrderTrackingProcess::new(
                self.db(),
                Arc::clone(runtime),
                self.authorization(),
            )
        })
    }

    /// 返回按账号独立领取的供应商资金调查入口。
    /// 无；账号、真实资金来源及处理权限来自服务端绑定。
    /// 已登记协议时返回共享调查器；缺失实际资金能力的连接不会发起请求。
    pub fn supplier_funds_worker(&self) -> Option<Arc<SupplierFundsInvestigationWorker>> {
        self.external_connectors.order_connectors.as_ref().map(|registry| {
            Arc::new(SupplierFundsInvestigationWorker::new(
                self.db(),
                registry.clone(),
                self.supplier_payment_tasks(),
            ))
        })
    }

    /// 返回拉取消息调度入口；只按实际消息能力领取账号，不推导回调身份。
    /// 已注册协议返回调度器；未配置时返回 None。
    pub fn supplier_message_worker(&self) -> Option<SupplierMessageWorker> {
        self.external_connectors.order_connectors.as_ref().map(|registry| {
            SupplierMessageWorker::new(
                self.db(),
                registry.clone(),
                self.sensitive_data().as_ref().clone(),
                self.supplier_message_catalog(),
            )
        })
    }

    /// 为订单履约查询和持久化装配供应商履约领域服务；需要协议调用时走单独的执行入口。
    pub fn supplier_fulfillment_service(&self) -> SupplierFulfillmentService {
        crate::wiring::scoped_fulfillment_service(self.db(), self.authorization())
            .with_registry(Arc::clone(&self.external_connectors.supplier_reference_registry))
    }

    /// 装配原网关、统一授权与异常处理事实的供应商履约流程。
    /// 保留任务事实端口和身份工厂的跨域执行入口。
    pub fn supplier_fulfillment_process(
        &self,
    ) -> erp_fulfillment_execution::supply_execution::SupplierFulfillmentProcess {
        erp_fulfillment_execution::supply_execution::SupplierFulfillmentProcess::new(
            self.db(),
            Arc::clone(&self.external_connectors.supplier_fulfillment),
            crate::wiring::fulfillment_order_access(self.db(), self.authorization()),
            crate::wiring::MongoFulfillmentExceptionHandlers::shared(self.db()),
            crate::wiring::supplier_fulfillment_identity(self.db(), self.rbac(), self.authorization()),
        )
        .with_registry(Arc::clone(&self.external_connectors.supplier_reference_registry))
    }

    /// 从当前组合根读取各外部连接器的配置状态，供 HTTP `/ready` 使用。
    pub const fn external_connector_readiness(&self) -> ExternalConnectorReadiness {
        self.external_connectors.readiness
    }

    /// 返回启动时固定的 S3 存储客户端。
    /// 返回所有上传 handler 共享的单例客户端；S3 配置变更需重启后生效。
    pub fn storage(&self) -> &S3Storage {
        self.storage.as_ref()
    }

    /// 返回启动时固定的敏感数据编解码器。
    /// 返回敏感资料 Service 共享的进程内单例；启动密钥变化后必须先迁移既有密文。
    pub fn sensitive_data(&self) -> Arc<SensitiveDataCodec> {
        Arc::clone(&self.sensitive_data)
    }

    /// 为主体档案维护装配带审计和供应商角色适配的领域服务。
    pub fn party_service(&self) -> erp_party::PartyService {
        crate::wiring::party_service(self.db(), self.authorization())
    }

    /// 在读取或维护主体联系人时构造主体域用例，复用应用层装配的身份与审计能力。
    pub fn party_contact_service(&self) -> erp_party::PartyContactService {
        crate::wiring::party_contact_service(self.db(), self.sensitive_data(), self.authorization())
    }

    /// 为主体地址查询和维护构造主体域用例，复用组合层适配器。
    pub fn party_address_service(&self) -> erp_party::PartyAddressService {
        crate::wiring::party_address_service(self.db(), self.sensitive_data(), self.authorization())
    }

    /// 为主体银行账户维护构造业务服务，注入共享敏感数据编解码器及组合层端口。
    pub fn party_bank_account_service(&self) -> erp_party::PartyBankAccountService {
        crate::wiring::party_bank_account_service(self.db(), self.sensitive_data(), self.authorization())
    }

    /// 为主体税务资料读写构造领域服务，复用组合层端口。
    pub fn party_tax_profile_service(&self) -> erp_party::PartyTaxProfileService {
        crate::wiring::party_tax_profile_service(self.db(), self.authorization())
    }

    /// 为客户账号查询和维护装配客户域服务，复用应用共享授权。
    pub fn customer_service(&self) -> erp_customer::CustomerService {
        crate::wiring::scoped_customer_service(self.db(), self.authorization())
    }

    /// 为查看及维护客户责任归属构造领域服务，复用同一授权源。
    pub fn customer_assignment_service(&self) -> erp_customer::CustomerAssignmentService {
        crate::wiring::scoped_customer_assignment_service(self.db(), self.authorization())
    }

    /// 为完整客户档案的跨域办理装配 Process，统一接入主体及客户授权事实。
    pub fn customer_profile_process(&self) -> erp_master_data::CustomerProfileProcess {
        erp_master_data::CustomerProfileProcess::new(
            self.db(),
            self.sensitive_data(),
            crate::wiring::customer_access(self.db(), self.authorization()),
            self.authorization(),
        )
    }

    /// 装配客户、主体及账号名称的授权详情读模型。
    /// 不缓存授权结果的客户资料读取入口。
    pub fn customer_profile_read_service(&self) -> CustomerProfileReadService {
        let authorization = self.authorization();
        CustomerProfileReadService::new(
            self.db(),
            self.sensitive_data(),
            CustomerAccess::new(self.db(), authorization.clone()),
            authorization,
        )
    }

    /// 装配履约订单、账号姓名与当前 W26 处理人的授权列表。
    /// 不缓存范围结果的履约列表读模型。
    pub fn supplier_fulfillment_list_read_service(&self) -> SupplierFulfillmentListReadService {
        SupplierFulfillmentListReadService::new(self.db(), Arc::new(self.supplier_fulfillment_service()))
    }

    /// 为供应商列表和详情装配授权、主体事实及敏感字段揭示能力。
    pub fn supplier_service(&self) -> erp_supplier::SupplierService {
        crate::wiring::scoped_supplier_service_with_sensitive(
            self.db(),
            self.authorization(),
            self.sensitive_data(),
        )
    }

    /// 为供应商完整档案的跨域修订装配流程，使用共享授权、供应商范围和敏感数据编解码器。
    pub fn supplier_profile_process(&self) -> erp_master_data::SupplierProfileProcess {
        erp_master_data::SupplierProfileProcess::new(
            self.db(),
            self.sensitive_data(),
            self.authorization(),
            crate::wiring::supplier_access(self.db(), self.authorization()),
        )
    }

    /// 为商品及 SKU 领域操作装配带授权、审计和文件资产适配的业务服务。
    pub fn catalog_service(&self) -> erp_catalog::CatalogService {
        crate::wiring::scoped_catalog_service(self.db(), self.authorization())
    }

    /// 为仓库档案和策略维护装配领域服务，接入身份、审计及指纹能力。
    pub fn warehouse_service(&self) -> erp_warehouse::WarehouseService {
        crate::wiring::warehouse_service(self.db(), self.rbac(), self.authorization())
    }

    /// 演示主数据服务。是否允许写入由配置 `demo.master_data` 决定。
    /// 返回绑定当前数据库和授权快照的服务。
    pub fn demo_master_data_process(
        &self,
    ) -> erp_demo_data::demo_master_data::DemoMasterDataProcess<WorkflowAuth> {
        erp_demo_data::demo_master_data::DemoMasterDataProcess::new(
            self.db(),
            self.demo_runtime_ports(),
            self.rbac(),
            self.authorization(),
            self.config_snapshot().demo.master_data_enabled(),
            self.storage().clone(),
            self.config_snapshot().app.secret.as_bytes(),
        )
    }

    /// 在查询或终止现有合同时构造合同域服务，使用进程共享授权源。
    pub fn contract_service(&self) -> erp_contract::ContractService {
        crate::wiring::scoped_contract_service(self.db(), self.authorization())
    }

    /// 在同一快照装配合同授权、修订文件关联与文件资产读取。
    /// 合同附件元数据及预览读取用例。
    /// 构造不执行I/O。
    pub fn contract_attachments(&self) -> ContractAttachmentReadService {
        ContractAttachmentReadService::new(
            self.db(),
            contract_access(self.db(), self.authorization()),
            self.file_asset_service(),
        )
    }

    /// 装配合同模板和领号服务。
    /// 本域服务及公司、审计 Port。
    pub fn contract_template_service(&self) -> ContractTemplateService {
        contract_template_service(self.db(), self.authorization())
    }

    /// 为历史导入查询装配导入域服务，接入批量任务身份适配器和共享授权。
    pub fn legacy_import_service(&self) -> erp_import::LegacyImportService {
        crate::wiring::legacy_import_service(self.db(), self.authorization())
    }

    /// 为库存查询装配领域服务，复用共享授权和仓库、商品等外域事实适配器。
    pub fn inventory_service(&self) -> erp_inventory::InventoryService {
        crate::wiring::inventory_service(self.db(), self.authorization())
    }

    /// 为库存调整单提交、撤回及过账装配编排流程，使用共享 RBAC 与授权服务。
    pub fn inventory_adjustment_process(&self) -> erp_fulfillment_execution::InventoryAdjustmentProcess {
        crate::wiring::inventory_adjustment_process(self.db(), self.rbac(), self.authorization())
    }
}

fn integration_work_items(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> impl Fn() -> WorkItemService<WorkflowAuth> + Send + Sync {
    move || work_item_service(db.clone(), rbac.clone(), authorization.clone())
}

#[cfg(test)]
mod tests {
    use super::{Config, ConnectorMode, ExternalConnectorPorts, ExternalConnectorReadiness};

    #[tokio::test]
    async fn application_clones_share_complete_authorization_instance() {
        use std::sync::Arc;

        use config::SafeConfig;
        use mongodb::Client;
        use mongodb::options::ClientOptions;
        use storage::{S3Storage, S3StorageConfig};

        use super::Application;

        let options = ClientOptions::parse("mongodb://127.0.0.1:1").await.unwrap();
        let db = Client::with_options(options).unwrap().database("application_authorization_unit");
        let storage = S3Storage::new(S3StorageConfig::new(
            "test",
            "cn-south-1",
            "test-key",
            "test-secret",
            "https://cdn.example.com",
        ))
        .unwrap();
        let app = Application::new(db, SafeConfig::new(connector_config("")), storage);
        let first = app.authorization();
        let second = app.clone().authorization();
        assert!(Arc::ptr_eq(&first, &second));
        assert!(matches!(
            app.resource_grants().tick("", 1).await,
            Err(erp_identity::Error::ValidationError(message)) if message == "领取令牌不能为空"
        ));
        let _ = app.integration_resolution();
        let _ = app.supplier_fulfillment_process();
    }

    pub(super) fn connector_config(supplier: &str) -> Config {
        Config::from_toml_str(&format!(
            r#"
            [xxl_job]
admin_url = "http://admin.invalid/xxl-job-admin"
executor_url = "http://worker.invalid:10002"
app_name = "erp-test"
access_token = "test-token-123456"

[app]
            port=10001
            secret="test-secret-that-is-at-least-32-bytes"
            [database]
            uri="mongodb://localhost:27017"
            db_name="test"
            [s3]
            bucket="erp-assets"
            region="cn-south-1"
            endpoint="https://s3.example.com"
            access_key_id="test-access-key"
            secret_access_key="test-secret-key"
            key_prefix="erp/uploads"
            public_base_url="https://cdn.example.com"
            {supplier}
        "#
        ))
        .unwrap()
    }

    #[test]
    fn supplier_config_assembles_protocol_ports_without_enabling_legacy_dispatch() {
        for supplier in ["", "[dangaoshushu]\nenabled=false"] {
            let ports = ExternalConnectorPorts::from_config(&connector_config(supplier)).unwrap();
            assert!(ports.dangaoshushu.is_none());
            assert_eq!(ports.readiness.supplier_api, ConnectorMode::FailClosed);
        }
        let config = connector_config(
            "[dangaoshushu]\nenabled=true\nchannel_no='test-channel'\nprivate_key='test-key'",
        );
        let ports = ExternalConnectorPorts::from_config(&config).unwrap();
        assert!(ports.dangaoshushu.is_some());
        assert_eq!(ports.readiness.supplier_api, ConnectorMode::Configured);
        assert_eq!(ports.readiness.supplier_reference_registry, ConnectorMode::Configured);
        assert_eq!(ports.readiness.supplier_fulfillment, ConnectorMode::FailClosed);
        assert!(!ports.readiness.is_ready());
    }

    #[test]
    fn readiness_requires_every_external_port() {
        let configured = ExternalConnectorReadiness {
            supplier_api: ConnectorMode::Configured,
            supplier_reference_registry: ConnectorMode::Configured,
            supplier_fulfillment: ConnectorMode::Configured,
        };
        assert!(configured.is_ready());

        assert!(
            !ExternalConnectorReadiness { supplier_api: ConnectorMode::FailClosed, ..configured }.is_ready()
        );
        assert!(
            !ExternalConnectorReadiness {
                supplier_reference_registry: ConnectorMode::FailClosed,
                ..configured
            }
            .is_ready()
        );
    }
}

mod supplier_operations;
