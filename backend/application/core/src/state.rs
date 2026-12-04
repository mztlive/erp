//! Web API 与 Worker 共用的进程状态及启动期句柄。
use std::sync::Arc;

use config::{Config, SafeConfig};
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_notification::NotificationService;
use erp_party::SensitiveDataCodec;
use erp_runtime_ports::ReturnFinancePort;
use erp_workflow::ApprovalNotificationOutboxPort;
use erp_workflow::service::approval::execution::ApprovalRuntimeService;
use mongodb::Database;
use storage::S3Storage;
use tokio::sync::watch;

use crate::ExternalConnectorReadiness;

/// 进程启动时装配并注入的统一授权句柄。
pub struct ApplicationAuthorization {
    pub rbac: SharedRbacService,
    pub authorization: Arc<AuthorizationService>,
}

/// 进程启动时装配并注入的审批和通知服务。
pub struct ApplicationApproval {
    pub approval_runtime_service: Arc<ApprovalRuntimeService>,
    pub approval_outbox: Arc<ApprovalNotificationOutboxPort>,
    pub notifications: NotificationService,
}

#[derive(Clone)]
pub struct Application {
    db: Database,
    config: SafeConfig,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
    storage: Arc<S3Storage>,
    sensitive_data: Arc<SensitiveDataCodec>,
    approval_runtime_service: Arc<ApprovalRuntimeService>,
    approval_outbox: Arc<ApprovalNotificationOutboxPort>,
    notifications: NotificationService,
    external_connector_readiness: ExternalConnectorReadiness,
    return_finance: Arc<dyn ReturnFinancePort>,
}

impl Application {
    /// 返回进程共享的统一授权服务。
    /// 进程启动时通过完整绑定校验构造的 `Arc<AuthorizationService>`。
    pub fn authorization(&self) -> Arc<AuthorizationService> {
        Arc::clone(&self.authorization)
    }

    /// 在进程启动时用选定的外部连接器和共享基础资源装配应用，API 与 Worker 从同一组合根获取业务端口。
    pub fn new_with_connectors(
        db: Database,
        config: SafeConfig,
        storage: S3Storage,
        external_connector_readiness: ExternalConnectorReadiness,
        approval: ApplicationApproval,
        return_finance: Arc<dyn ReturnFinancePort>,
        authorization: ApplicationAuthorization,
    ) -> Self {
        let sensitive_data =
            Arc::new(SensitiveDataCodec::from_secret(config.snapshot().app.secret.as_bytes()));
        let ApplicationAuthorization { rbac, authorization } = authorization;
        let ApplicationApproval { approval_runtime_service, approval_outbox, notifications } = approval;
        Self {
            db,
            config,
            rbac,
            authorization,
            storage: Arc::new(storage),
            sensitive_data,
            approval_runtime_service,
            approval_outbox,
            notifications,
            external_connector_readiness,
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

    /// 取出进程启动时装配的共享审批运行时，供 HTTP 及业务编排复用；未切换到该运行时的类型仍须拒绝执行。
    pub fn approval_runtime_service(&self) -> Arc<ApprovalRuntimeService> {
        Arc::clone(&self.approval_runtime_service)
    }

    /// 取出共享审批通知 outbox 端口，供调用方使用工作流合同而非直接访问审批仓储。
    pub fn approval_outbox_port(&self) -> Arc<ApprovalNotificationOutboxPort> {
        Arc::clone(&self.approval_outbox)
    }

    /// 从当前组合根读取各外部连接器的配置状态，供 HTTP `/ready` 使用。
    pub const fn external_connector_readiness(&self) -> ExternalConnectorReadiness {
        self.external_connector_readiness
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
}
