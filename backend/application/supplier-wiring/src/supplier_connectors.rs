//! 使用同一启动快照和应用数据库装配协议，京东令牌存在不构成写操作授权。
use std::sync::Arc;

use config::{Config, JdVopConfig};
use erp_connector_dangaoshushu::DangaoshushuRuntime;
use erp_connector_jd_vop::JdVopRuntime;
use erp_connector_jd_vop::authorization_http::ReqwestAuthorizationHttp;
use erp_connector_jd_vop::http_transport::JdVopHttpTransport;
use erp_connector_jd_vop::oauth_http::OAuthHttp;
use erp_sensitive_data::SensitiveDataCodec;
use erp_supplier_catalog::supplier_catalog_callbacks::SupplierCatalogCallbackProcess;
pub use erp_supplier_orders::supplier_credentials::JdVopCredentialMaintenance;
use erp_supplier_orders::supplier_credentials::MongoJdVopTokenProvider;
use erp_supplier_orders::supplier_credentials::authorization::JdVopAuthorizationProcess;
use erp_supplier_orders::{Result as ProcessResult, supplier_callbacks};
use erp_supply::connector_registry::SupplierConnectorRegistry;
use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::entity::supplier_api::SupplierConnectorType;
use erp_supply::ports::connector::callback::{CallbackReply, CallbackRequest};
use erp_supply::ports::connector::common::{ConnectorError, ConnectorResult};
use erp_supply::ports::jd_vop::authorization::{AuthorizationError, AuthorizationHttp};
use erp_supply::ports::jd_vop::token::{JdVopTokenProvider, token_error};
use erp_supply::ports::supplier_api_gateway::ClassifiedError;
use erp_supply::ports::supplier_reference_registry::SupplierReferenceRegistry;
use mongodb::Database;

use super::{ConnectorMode, SupplierServices, SupplierWiring};
use crate::errors::supplier_callback_missing;

impl SupplierServices<'_> {
    /// 装配指定京东连接的页面授权入口，复用应用共享任务生命周期。
    /// 无；账号配置只从SafeConfig当前快照读取。
    /// 不发送HTTP的授权用例，未配置时状态保持未就绪。
    /// 不返回错误，敏感配置错误由用例转换为脱敏状态。
    pub fn jd_vop_authorization_process(&self) -> JdVopAuthorizationProcess {
        let config = self.application.config_snapshot();
        JdVopAuthorizationProcess::new(
            self.application.db(),
            config.jd_vop.as_ref(),
            self.application.authorization(),
            self.wiring.jd_vop_authorization.clone(),
            config
                .jd_vop
                .as_ref()
                .ok_or(AuthorizationError::Unavailable)
                .map(|settings| {
                    #[cfg(feature = "test-support")]
                    if let Some(port) = self.wiring.jd_vop_oauth_loopback_port {
                        return ReqwestAuthorizationHttp::with_loopback_fixture(settings, port);
                    }
                    ReqwestAuthorizationHttp::new(settings)
                })
                .map(|http| Arc::new(http) as Arc<dyn AuthorizationHttp>),
        )
    }

    /// 按注册表接收供应商回调并可靠保存证据。
    /// 已持久化后的协议应答。
    /// 未装配、验签、绑定或持久化失败时拒绝。
    pub async fn receive_supplier_callback(
        &self,
        kind: SupplierConnectorType,
        connection: &str,
        request: &CallbackRequest<'_>,
    ) -> ProcessResult<CallbackReply> {
        let registry = self.wiring.order_connectors.as_ref().ok_or_else(supplier_callback_missing)?;
        supplier_callbacks::receive(
            &self.application.db(),
            registry,
            &self.application.sensitive_data(),
            kind,
            connection,
            request,
        )
        .await
    }

    /// 返回商品回调的补查及来源应用消费者。
    /// 配置协议后返回流程，否则返回 None。
    pub fn supplier_catalog_callback_process(&self) -> Option<SupplierCatalogCallbackProcess> {
        self.wiring.order_connectors.as_ref().map(|runtime| {
            SupplierCatalogCallbackProcess::scoped(
                self.application.db(),
                Arc::clone(runtime),
                self.application.authorization(),
            )
        })
    }

    // 返回独立于新增下单开关的账号凭据维护任务。
    // 无；仅使用技术启用时已装配的同一个凭据提供器。
    // 已启用京东返回维护对象；停用技术配置时返回 None。
    pub fn jd_vop_credential_maintenance(&self) -> Option<Arc<JdVopCredentialMaintenance>> {
        self.wiring.jd_vop_credentials.clone()
    }
}

impl SupplierWiring {
    /// 停止接受新的京东授权保存任务，等待已启动的任务完成。
    pub async fn shutdown_jd_vop_authorization(&self) -> Result<(), AuthorizationError> {
        self.jd_vop_authorization.shutdown().await
    }

    /// 装配不需要数据库凭据的供应商，禁止为已启用京东登记空传输。
    /// `config` 是 SafeConfig 的同一启动快照。
    /// 返回原供应商或失败关闭端口；京东必须改用 from_database。
    /// 已启用京东而缺少 Mongo 凭据提供器，或协议配置无效时拒绝。
    pub fn from_config(config: &Config) -> ConnectorResult<Self> {
        Self::with_jd_tokens(config, None)
    }

    /// 在应用数据库就绪后装配京东认证、已核实执行资料及已有供应商协议。
    /// `config` 为启动快照，`db` 为应用当前数据库；不单独建立凭据数据库连接。
    /// 京东缺省只读；有受控消息或执行资料时装配对应能力。
    /// 凭据、加密密钥、调用渠道或 HTTP 构造无效时返回脱敏错误。
    pub fn from_database(config: &Config, db: Database) -> ConnectorResult<Self> {
        let tokens = config
            .jd_vop
            .as_ref()
            .filter(|settings| settings.enabled)
            .map(|settings| {
                MongoJdVopTokenProvider::new(
                    db,
                    settings,
                    Arc::new(OAuthHttp::new(settings.timeout_seconds).map_err(|_| token_error())?),
                )
                .map(|provider| Arc::new(provider) as Arc<dyn JdVopTokenProvider>)
            })
            .transpose()?;
        Self::with_jd_tokens(config, tokens)
    }

    fn with_jd_tokens(config: &Config, tokens: Option<Arc<dyn JdVopTokenProvider>>) -> ConnectorResult<Self> {
        let mut ports = Self::fail_closed();
        let mut registry = SupplierConnectorRegistry::default();
        if let Some(settings) = config.dangaoshushu.as_ref().filter(|settings| settings.enabled) {
            let runtime = Arc::new(DangaoshushuRuntime::new(settings.clone())?);
            registry
                .register(SupplierConnectorType::Dangaoshushu, runtime.clone())
                .map_err(registry_error)?;
            ports.dangaoshushu = Some(runtime);
            ports.readiness.supplier_api = ConnectorMode::Configured;
            ports.readiness.supplier_reference_registry = ConnectorMode::Configured;
        }
        if let Some(settings) = config.jd_vop.as_ref().filter(|settings| settings.enabled) {
            let tokens = tokens.ok_or_else(|| {
                unavailable(
                    "JD_VOP_MONGO_PROVIDER_REQUIRED",
                    "京东只读连接须在应用数据库就绪后装配凭据提供器",
                )
            })?;
            ports.jd_vop_credentials = Some(Arc::new(JdVopCredentialMaintenance::new(
                settings.credential_id.clone(),
                tokens.clone(),
            )));
            let runtime = Arc::new(jd_runtime(config, settings, tokens)?);
            registry.register(SupplierConnectorType::JdVop, runtime).map_err(registry_error)?;
            // Configured 仅表达已注入读取实现；账号授权仍由真实只读健康检查核验。
            ports.readiness.supplier_api = ConnectorMode::Configured;
            ports.readiness.supplier_reference_registry = ConnectorMode::Configured;
        }
        let registry = Arc::new(registry);
        if registry.is_available() {
            ports.order_connectors = Some(registry.clone());
        }
        ports.supplier_api = registry.clone();
        ports.supplier_reference_registry = registry;
        Ok(ports)
    }
}

fn jd_runtime(
    config: &Config,
    settings: &JdVopConfig,
    tokens: Arc<dyn JdVopTokenProvider>,
) -> ConnectorResult<JdVopRuntime> {
    settings.validate().map_err(|_| unavailable("JD_VOP_CONFIG_INVALID", "京东启动配置不完整"))?;
    let transport = Arc::new(JdVopHttpTransport::new(settings.clone(), tokens)?);
    JdVopRuntime::from_configured_transport(
        settings.clone(),
        transport.clone(),
        transport,
        Arc::new(SensitiveDataCodec::from_secret(config.app.secret.as_bytes())),
    )
}

fn unavailable(code: &str, summary: &str) -> ConnectorError {
    ConnectorError {
        class: SupplierFailureClass::CapabilityGap,
        code: code.into(),
        summary: summary.into(),
        retry_after: None,
    }
}

fn registry_error(error: ClassifiedError) -> ConnectorError {
    ConnectorError { class: error.class, code: error.code, summary: error.summary, retry_after: None }
}

#[cfg(test)]
mod tests;
