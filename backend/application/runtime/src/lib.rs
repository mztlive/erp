//! API 与 Worker 共用的资源初始化、配置监听与进程生命周期。
mod indexes;
pub mod notification_sources;
mod shutdown;
mod telemetry;

use std::sync::Arc;

use config::{Config, S3Config, SafeConfig};
use erp_app::{Application, ApplicationAuthorization, ApplicationSupport};
use erp_approval_dispatch::LiveApprovalActions;
use erp_approval_runtime::startup::{ApprovalServices, build};
use erp_audit::shared_rbac_service;
use erp_flow_wiring::return_finance;
use erp_resource_grants::ResourceGrantRuntime;
use erp_supplier_wiring::SupplierWiring;
use erp_workflow::service::document_registry::support_documents::MongoBusinessDocument;
use erp_workflow::{ApprovalDomainActionPort, ApprovalNotificationOutboxPort, ApprovalRuntimeService};
use mongodb::Database;
#[cfg(feature = "test-support")]
pub use mongodb::Database as TestDatabase;
pub use shutdown::{drain, shutdown_signal};
use storage::{S3Storage, S3StorageConfig};
use telemetry::{TracingConfig, TracingGuard, init_tracing};
use tokio::task::JoinHandle;
use tracing::{info, warn};

/// 进程启动和退出错误。
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// 由进程入口注入实际消费者的业务服务。
pub struct ProcessServices {
    pub suppliers: SupplierWiring,
    pub resource_grants: ResourceGrantRuntime,
    pub approval_runtime: Arc<ApprovalRuntimeService>,
    pub approval_outbox: Arc<ApprovalNotificationOutboxPort>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DbConfigKey {
    uri: String,
    db_name: String,
}

impl DbConfigKey {
    // 从启动或热更新快照提取 URI 和库名，用来判断当前 MongoDB 连接是否需要靠重启切换。
    fn from_config(config: &Config) -> Self {
        Self { uri: config.database.uri.clone(), db_name: config.database.db_name.clone() }
    }
}

/// 初始化日志与可热更新的配置。进程持有日志 guard 直至退出。
pub async fn load(service_name: &str) -> Result<(TracingGuard, SafeConfig)> {
    let tracing_config = TracingConfig {
        env_filter: std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string()),
        log_to_file: env_flag("LOG_TO_FILE"),
        log_directory: "logs".to_string(),
        log_file_prefix: service_name.to_string(),
        json_format: std::env::var("LOG_FORMAT").unwrap_or_default() == "json",
        otel_enabled: otel_exporter_enabled(),
        service_name: non_empty_env("OTEL_SERVICE_NAME").unwrap_or_else(|| service_name.to_string()),
    };

    let tracing_guard = init_tracing(tracing_config)?;

    let config = SafeConfig::from_args().await?;
    let app_port = config.snapshot().app.port;

    info!("Starting application with config: {}", app_port);

    Ok((tracing_guard, config))
}

// 读取启动环境的布尔开关，仅把去空白并忽略大小写后的 `1`、`true`、`yes` 视为开启。
fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .ok()
        .is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}

// 读取并裁剪可选的环境配置；将缺失和纯空白统一视为未设置，供 telemetry 配置回退。
fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

// 启动时读取 trace 专用或通用 OTLP endpoint 以及 SDK 禁用项；没有 endpoint 时不向默认 Collector 发请求。
fn otel_exporter_enabled() -> bool {
    let traces_endpoint = non_empty_env("OTEL_EXPORTER_OTLP_TRACES_ENDPOINT");
    let endpoint = non_empty_env("OTEL_EXPORTER_OTLP_ENDPOINT");
    should_enable_otel(env_flag("OTEL_SDK_DISABLED"), traces_endpoint.as_deref(), endpoint.as_deref())
}

// 用已解析配置判定是否初始化 OTLP：SDK 必须启用，并优先检查 trace 专用 endpoint；否则使用通用值。
fn should_enable_otel(sdk_disabled: bool, traces_endpoint: Option<&str>, endpoint: Option<&str>) -> bool {
    !sdk_disabled && traces_endpoint.or(endpoint).is_some_and(|value| !value.trim().is_empty())
}

/// 以共享 RBAC 装配并校验全部授权绑定，随后连接记录授权业务事实。
fn authorization(db: Database) -> erp_identity::Result<(ApplicationAuthorization, ResourceGrantRuntime)> {
    let rbac = shared_rbac_service(db.clone());
    let authorization = erp_auth_wiring::build(db.clone(), rbac.clone())?;
    let resource_grants = erp_auth_wiring::build_resource_grants(db, authorization.clone());
    Ok((ApplicationAuthorization { rbac, authorization }, resource_grants))
}

// 使用进程共享授权连接审批执行服务和通知发送。
fn approval(
    db: Database,
    authorization: &ApplicationAuthorization,
    actions: Arc<dyn ApprovalDomainActionPort>,
) -> ApprovalServices {
    build(db, authorization.rbac.clone(), authorization.authorization.clone(), actions)
}

/// 为路由单元测试组装完整授权和失败关闭的跨域写入端口。
#[cfg(any(test, feature = "test-support"))]
pub fn assemble_fail_closed(
    db: Database,
    config: SafeConfig,
    storage: S3Storage,
) -> Result<(Application, ProcessServices)> {
    assemble_probe_application(db, config, storage, erp_app::ExternalConnectorReadiness::FAIL_CLOSED)
}

/// 为就绪探针集成用例装配独立的连接器配置状态。
#[cfg(feature = "test-support")]
pub fn assemble_readiness_fixture(
    db: Database,
    config: SafeConfig,
    readiness: erp_app::ExternalConnectorReadiness,
) -> Result<(Application, ProcessServices)> {
    let storage = build_storage(&config.snapshot().s3)?;
    assemble_probe_application(db, config, storage, readiness)
}

#[cfg(any(test, feature = "test-support"))]
fn assemble_probe_application(
    db: Database,
    config: SafeConfig,
    storage: S3Storage,
    readiness: erp_app::ExternalConnectorReadiness,
) -> Result<(Application, ProcessServices)> {
    use erp_runtime_ports::FailClosedReturnFinance;
    use erp_workflow::FailClosedApprovalActionPort;

    let (authorization, resource_grants) = authorization(db.clone())?;
    let suppliers = SupplierWiring::fail_closed();
    let ApprovalServices { runtime: approval_runtime, outbox: approval_outbox, notifications } =
        approval(db.clone(), &authorization, Arc::new(FailClosedApprovalActionPort));
    let support =
        ApplicationSupport { business_documents: MongoBusinessDocument::shared(db.clone()), notifications };
    let application = Application::new_with_connectors(
        db,
        config,
        storage,
        readiness,
        support,
        Arc::new(FailClosedReturnFinance),
        authorization,
    );
    Ok((application, ProcessServices { suppliers, resource_grants, approval_runtime, approval_outbox }))
}

/// 连接共享资源，验证事务支持并建立各领域索引。
pub async fn connect(cfg: SafeConfig, config: &Config) -> Result<(Application, ProcessServices)> {
    let (_, db) = persistence_core::connect(&config.database.uri, &config.database.db_name).await?;
    let (state, services) = build_live_application(db, cfg, config)?;
    ensure_database_ready(&state.db()).await?;
    Ok((state, services))
}

/// 在给定隔离数据库句柄上装配完整生产业务服务，供集成测试槽位在毫秒级重置后重建内存状态。
#[cfg(feature = "test-support")]
pub fn assemble_live(
    db: Database,
    cfg: SafeConfig,
    config: &Config,
) -> Result<(Application, ProcessServices)> {
    build_live_application(db, cfg, config)
}

/// 验证测试数据库副本集事务能力并建立全部领域索引。
#[cfg(feature = "test-support")]
pub async fn ensure_live_indexes(db: &Database) -> Result<()> {
    ensure_database_ready(db).await
}

fn build_live_application(
    db: Database,
    cfg: SafeConfig,
    config: &Config,
) -> Result<(Application, ProcessServices)> {
    let storage = build_storage(&config.s3)?;
    let suppliers = SupplierWiring::from_database(config, db.clone())?;
    let (authorization, resource_grants) = authorization(db.clone())?;
    let actions = LiveApprovalActions::build(
        db.clone(),
        authorization.rbac.clone(),
        authorization.authorization.clone(),
    );
    let ApprovalServices { runtime: approval_runtime, outbox: approval_outbox, notifications } =
        approval(db.clone(), &authorization, actions);
    let support =
        ApplicationSupport { business_documents: MongoBusinessDocument::shared(db.clone()), notifications };
    let state = Application::new_with_connectors(
        db.clone(),
        cfg,
        storage,
        suppliers.readiness(),
        support,
        return_finance(db),
        authorization,
    );
    ensure_registered_approval_policies()?;
    Ok((state, ProcessServices { suppliers, resource_grants, approval_runtime, approval_outbox }))
}

async fn ensure_database_ready(db: &Database) -> Result<()> {
    persistence_core::ensure_transaction_support(db).await?;
    crate::indexes::ensure_indexes(db).await?;
    Ok(())
}

/// 预热存储并监听配置，进程服务结束时停止监听。
pub async fn serve(
    state: Application,
    config: &Config,
    server: impl AsyncFnOnce(Application, u16) -> Result<()>,
) -> Result<()> {
    warm_storage_connection(state.storage()).await;
    let watcher = spawn_config_watcher(state.clone(), DbConfigKey::from_config(config), config.s3.clone());
    let result = server(state, config.app.port).await;
    watcher.abort();
    result
}

// 启动时给对象存储最多两秒完成首次连接预热，减少首个请求的 DNS/TLS 等待；失败只记日志，不阻止启动。
async fn warm_storage_connection(storage: &S3Storage) {
    match tokio::time::timeout(std::time::Duration::from_secs(2), storage.warm_connection()).await {
        Ok(Ok(())) => {},
        Ok(Err(_)) => warn!("Object storage connection warmup did not complete successfully"),
        Err(_) => warn!("Object storage connection warmup exceeded startup time limit"),
    }
}

// 启动前逐一验证所有固定单据类型能解析到有效审批政策；政策或权限值无效时中止，不用旧定义补齐。
fn ensure_registered_approval_policies() -> erp_workflow::Result<()> {
    for document_type in erp_workflow::service::approval::policy::ALL_DOCUMENT_TYPES {
        erp_workflow::service::approval::policy::policy_of(document_type)?;
    }
    Ok(())
}

// 按启动快照装配供上传及业务资产共用的 S3 客户端，绑定连接、凭证、键前缀和公开 URL；无效配置阻止装配。
fn build_storage(config: &S3Config) -> storage::Result<S3Storage> {
    S3Storage::new(S3StorageConfig {
        bucket: config.bucket.clone(),
        region: config.region.clone(),
        endpoint: config.endpoint.clone(),
        access_key_id: config.access_key_id.clone(),
        secret_access_key: config.secret_access_key.clone(),
        session_token: config.session_token.clone(),
        key_prefix: config.key_prefix.clone(),
        public_base_url: config.public_base_url.clone(),
        force_path_style: config.force_path_style,
    })
}

// 启动后监听配置变化。数据库连接与 RBAC 必须共用启动存储，S3 和 XXL 执行器也固定使用启动配置；相关配置变化只记录重启提示，不热切换。
fn spawn_config_watcher(
    state: Application,
    initial_db: DbConfigKey,
    initial_storage: S3Config,
) -> JoinHandle<()> {
    let mut receiver = state.subscribe_config();
    let active_xxl = state.config_snapshot().xxl_job;

    tokio::spawn(async move {
        let active_db = initial_db.clone();
        let mut observed_db = initial_db;
        let active_storage = initial_storage.clone();
        let mut observed_storage = initial_storage;
        let mut observed_xxl = active_xxl.clone();

        loop {
            let next_config = receiver.borrow().clone();
            let next_db = DbConfigKey::from_config(&next_config);
            if next_config.xxl_job != observed_xxl {
                warn!(
                    restart_required = next_config.xxl_job != active_xxl,
                    "XXL 配置变更不热切换；执行器继续使用启动配置"
                );
                observed_xxl = next_config.xxl_job.clone();
            }

            if next_db != observed_db {
                if database_change_requires_restart(&active_db, &next_db) {
                    warn!(
                        restart_required = true,
                        database_uri_changed = active_db.uri != next_db.uri,
                        database_name_changed = active_db.db_name != next_db.db_name,
                        "Database configuration change ignored at runtime; restart the application to apply it"
                    );
                } else {
                    info!(
                        restart_required = false,
                        "Database configuration reverted to the active startup value"
                    );
                }

                observed_db = next_db;
            }

            if next_config.s3 != observed_storage {
                log_storage_change(&active_storage, &next_config.s3);
                observed_storage = next_config.s3.clone();
            }

            let Ok(()) = receiver.changed().await else {
                info!("Config watcher stopped: sender dropped");
                return;
            };
        }
    })
}

// 提醒对象存储配置需重启时，只记录发生变化的配置类别；不打印凭据或配置值。
fn log_storage_change(active: &S3Config, requested: &S3Config) {
    if storage_change_requires_restart(active, requested) {
        warn!(
            restart_required = true,
            bucket_changed = active.bucket != requested.bucket,
            region_changed = active.region != requested.region,
            endpoint_changed = active.endpoint != requested.endpoint,
            credentials_changed = active.access_key_id != requested.access_key_id
                || active.secret_access_key != requested.secret_access_key
                || active.session_token != requested.session_token,
            key_prefix_changed = active.key_prefix != requested.key_prefix,
            public_base_url_changed = active.public_base_url != requested.public_base_url,
            force_path_style_changed = active.force_path_style != requested.force_path_style,
            "S3 configuration change ignored at runtime; restart the application to apply it"
        );
    } else {
        info!(restart_required = false, "S3 configuration reverted to the active startup value");
    }
}

// 把配置中心请求的 URI 和库名与启动值比较；任一项变化时提醒重启，不在监听器内重新连接。
fn database_change_requires_restart(active: &DbConfigKey, requested: &DbConfigKey) -> bool {
    active != requested
}

// 把请求的对象存储配置与正在使用的启动值比较，以决定是否提示重启而非热切换。
fn storage_change_requires_restart(active: &S3Config, requested: &S3Config) -> bool {
    active != requested
}

#[cfg(test)]
mod tests {
    use config::S3Config;

    use super::{
        DbConfigKey, database_change_requires_restart, ensure_registered_approval_policies, env_flag,
        should_enable_otel, storage_change_requires_restart,
    };

    // 为数据库配置热更新单测构造可分别改变 URI 或库名的比较值。
    fn database_key(uri: &str, db_name: &str) -> DbConfigKey {
        DbConfigKey { uri: uri.to_string(), db_name: db_name.to_string() }
    }

    #[test]
    fn database_change_should_require_restart() {
        let active = database_key("mongodb://127.0.0.1:27017", "app");
        let changed_uri = database_key("mongodb://127.0.0.1:27018", "app");
        let changed_name = database_key("mongodb://127.0.0.1:27017", "app_next");

        assert!(database_change_requires_restart(&active, &changed_uri));
        assert!(database_change_requires_restart(&active, &changed_name));
        assert!(!database_change_requires_restart(&active, &active));
    }

    #[test]
    fn registered_approval_policies_are_exhaustive_at_startup() {
        ensure_registered_approval_policies().expect("20 个固定类型必须已注册政策");
    }

    #[test]
    fn missing_environment_flag_is_disabled() {
        let name = format!("RS_PROJECT_TEMPLATE_MISSING_FLAG_{}", std::process::id());
        assert!(!env_flag(&name));
    }

    #[test]
    fn otel_exporter_requires_endpoint_and_enabled_sdk() {
        assert!(!should_enable_otel(false, None, None));
        assert!(!should_enable_otel(true, None, Some("http://collector:4317")));
        assert!(!should_enable_otel(false, Some("   "), None));
        assert!(should_enable_otel(false, Some("http://collector:4317"), None));
        assert!(should_enable_otel(false, None, Some("http://collector:4317")));
    }

    #[test]
    fn storage_change_should_require_restart() {
        let active = storage_config("erp-assets", "https://cdn.example.com");
        let changed_bucket = storage_config("erp-assets-next", "https://cdn.example.com");
        let changed_public_url = storage_config("erp-assets", "https://cdn-next.example.com");

        assert!(storage_change_requires_restart(&active, &changed_bucket));
        assert!(storage_change_requires_restart(&active, &changed_public_url));
        assert!(!storage_change_requires_restart(&active, &active));
    }

    // 为对象存储重启判定单测提供可改字段的启动配置基线。
    fn storage_config(bucket: &str, public_base_url: &str) -> S3Config {
        S3Config {
            bucket: bucket.to_string(),
            region: "cn-south-1".to_string(),
            endpoint: Some("https://s3.example.com".to_string()),
            access_key_id: "access-key".to_string(),
            secret_access_key: "secret-key".to_string(),
            session_token: None,
            key_prefix: Some("erp/uploads".to_string()),
            public_base_url: public_base_url.to_string(),
            force_path_style: false,
        }
    }
}

#[cfg(test)]
mod application_tests {
    #[tokio::test]
    async fn application_clones_share_complete_authorization_instance() {
        use std::sync::Arc;

        use config::SafeConfig;
        use mongodb::Client;
        use mongodb::options::ClientOptions;
        use storage::{S3Storage, S3StorageConfig};

        use super::{Config, assemble_fail_closed};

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
        let config = Config::from_toml_str(
            r#"
            [xxl_job]
            admin_url = "http://admin.invalid/xxl-job-admin"
            executor_url = "http://worker.invalid:10002"
            app_name = "erp-test"
            access_token = "test-token-123456"
            [app]
            port = 10001
            secret = "test-secret-that-is-at-least-32-bytes"
            [database]
            uri = "mongodb://localhost:27017"
            db_name = "test"
            [s3]
            bucket = "erp-assets"
            region = "cn-south-1"
            endpoint = "https://s3.example.com"
            access_key_id = "test-access-key"
            secret_access_key = "test-secret-key"
            key_prefix = "erp/uploads"
            public_base_url = "https://cdn.example.com"
            "#,
        )
        .unwrap();
        let (app, _) = assemble_fail_closed(db, SafeConfig::new(config), storage).unwrap();
        let first = app.authorization();
        let second = app.clone().authorization();
        assert!(Arc::ptr_eq(&first, &second));
    }
}
