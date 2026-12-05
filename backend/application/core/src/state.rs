//! Web API 与 Worker 共用的进程状态及启动期句柄。
use std::sync::Arc;

use config::{Config, SafeConfig};
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_notification::NotificationService;
use erp_runtime_ports::ReturnFinancePort;
use erp_sensitive_data::SensitiveDataCodec;
use erp_support::BusinessDocumentPort;
use mongodb::Database;
use storage::S3Storage;
use tokio::sync::watch;

use crate::ExternalConnectorReadiness;

/// 进程启动时装配并注入的统一授权句柄。
pub struct ApplicationAuthorization {
    pub rbac: SharedRbacService,
    pub authorization: Arc<AuthorizationService>,
}

/// 进程启动时装配并注入的支撑域服务和端口。
pub struct ApplicationSupport {
    pub business_documents: Arc<dyn BusinessDocumentPort>,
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
    business_documents: Arc<dyn BusinessDocumentPort>,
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
        support: ApplicationSupport,
        return_finance: Arc<dyn ReturnFinancePort>,
        authorization: ApplicationAuthorization,
    ) -> Self {
        let sensitive_data =
            Arc::new(SensitiveDataCodec::from_secret(config.snapshot().app.secret.as_bytes()));
        let ApplicationAuthorization { rbac, authorization } = authorization;
        let ApplicationSupport { business_documents, notifications } = support;
        Self {
            db,
            config,
            rbac,
            authorization,
            storage: Arc::new(storage),
            sensitive_data,
            business_documents,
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

    /// 返回文件资产与后台任务用例共用的单据读取端口。
    pub(crate) fn business_documents(&self) -> Arc<dyn BusinessDocumentPort> {
        Arc::clone(&self.business_documents)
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
