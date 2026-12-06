//! 业务 HTTP 进程启动和请求排空。
use std::net::SocketAddr;

use erp_app::Application;
use erp_identity::service::iam::ensure_identity_foundation;
use erp_identity::{AdminService, InitializeSuperAdminParams};
use erp_runtime::{ProcessServices, Result};
use tokio::sync::oneshot;
use tracing::{info, warn};

use crate::http::routes;
use crate::http::state::HttpState;

const INITIAL_ADMIN_ACCOUNT: &str = "admin";
const INITIAL_ADMIN_NAME: &str = "系统管理员";

/// 初始化身份数据，启动业务 HTTP 监听。
pub async fn run() -> Result<()> {
    let (_tracing, cfg) = erp_runtime::load("erp-web-api").await?;
    let config = cfg.snapshot();
    let (state, services) = erp_runtime::connect(cfg, &config).await?;
    erp_http_platform::demo_master_data::ensure_indexes(&state.db()).await?;
    initialize_identity(&state, config.bootstrap.initial_admin_password()).await?;
    erp_runtime::serve(state, &config, async move |state, port| serve(state, port, services).await).await
}

/// 集成测试单槽位持有的生产路由、后台任务句柄与运行时服务。
#[cfg(feature = "integration-test")]
pub struct IntegrationApp {
    pub router: axum::Router,
    pub resource_grants: erp_resource_grants::ResourceGrantRuntime,
    state: HttpState,
    suppliers: erp_supplier_wiring::SupplierWiring,
}

#[cfg(feature = "integration-test")]
impl IntegrationApp {
    /// 排空本槽位在请求期间派生的异步任务与外部授权后台协程，确保清库前无并发写入。
    pub async fn drain(self) {
        let Self { state, suppliers, .. } = self;
        tokio::join!(state.tasks().drain(), async {
            let _ = suppliers.shutdown_jd_vop_authorization().await;
        });
    }
}

/// 校验集成测试仅直连本机回环 MongoDB 副本集与专用 `erp_it` 前缀数据库。
#[cfg(feature = "integration-test")]
pub fn validate_integration_target(mongo_uri: &str, db_name: &str) -> Result<()> {
    let loopback_target = mongo_uri
        .strip_prefix("mongodb://127.0.0.1:")
        .and_then(|uri| uri.split_once('/'))
        .and_then(|(port, _)| port.parse::<u16>().ok())
        .is_some_and(|port| port != 0);
    let direct_connection = mongo_uri
        .split_once('?')
        .is_some_and(|(_, options)| options.split('&').any(|option| option == "directConnection=true"));
    if !loopback_target || !direct_connection {
        return Err("集成测试 MongoDB 必须直连本机副本集".into());
    }
    let valid_db_name = db_name == "erp_it"
        || db_name.strip_prefix("erp_it_").is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        });
    if !valid_db_name {
        return Err("集成测试数据库名须为 erp_it 或以 erp_it_ 开头".into());
    }
    Ok(())
}

/// 为首次启用的集成测试槽位建立全部生产索引、初始化根角色与管理员种子并返回应用实例。
#[cfg(feature = "integration-test")]
pub async fn prepare_slot_database(
    db: &erp_runtime::TestDatabase,
    mongo_uri: &str,
    admin_password: &str,
) -> Result<IntegrationApp> {
    validate_integration_target(mongo_uri, db.name())?;
    erp_runtime::ensure_live_indexes(db).await?;
    erp_http_platform::demo_master_data::ensure_indexes(db).await?;
    let (app, application) = build_slot_components(db.clone(), mongo_uri, admin_password)?;
    initialize_identity(&application, Some(admin_password)).await?;
    Ok(app)
}

/// 在已就绪并恢复基础种子的槽位数据库上同步重建全新内存状态与生产路由（耗时 < 1ms，清空 RBAC 内存快照等缓存）。
#[cfg(feature = "integration-test")]
pub fn build_slot_app(
    db: erp_runtime::TestDatabase,
    mongo_uri: &str,
    admin_password: &str,
) -> Result<IntegrationApp> {
    validate_integration_target(mongo_uri, db.name())?;
    let (app, _) = build_slot_components(db, mongo_uri, admin_password)?;
    Ok(app)
}

#[cfg(feature = "integration-test")]
fn build_slot_components(
    db: erp_runtime::TestDatabase,
    mongo_uri: &str,
    admin_password: &str,
) -> Result<(IntegrationApp, Application)> {
    use config::{AppConfig, Config, DatabaseConfig, S3Config, SafeConfig};

    let config = Config {
        xxl_job: None,
        app: AppConfig { port: 0, secret: format!("erp-it-in-process-jwt-signing-key:{admin_password}") },
        database: DatabaseConfig { uri: mongo_uri.to_owned(), db_name: db.name().to_owned() },
        s3: S3Config::new(
            "erp-integration",
            "us-east-1",
            "erp-it-storage-access-key",
            "erp-it-storage-secret",
            "http://127.0.0.1:1/erp-integration",
        )
        .with_endpoint("http://127.0.0.1:1")
        .with_force_path_style(true),
        bootstrap: Default::default(),
        demo: Default::default(),
        aliyun_ocr: None,
        contract_ai: None,
        purchase_mail: None,
        dangaoshushu: None,
        jd_vop: None,
    };
    let cfg = SafeConfig::new(config.clone());
    let (application, services) = erp_runtime::assemble_live(db, cfg, &config)?;
    let ProcessServices { suppliers, resource_grants, approval_runtime, .. } = services;
    let state = HttpState::from_application(application.clone());
    let router = routes::create(state.clone(), suppliers.clone(), resource_grants.clone(), approval_runtime);
    Ok((IntegrationApp { router, resource_grants, state, suppliers }, application))
}

async fn serve(state: Application, port: u16, services: ProcessServices) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    let state = HttpState::from_application(state);
    let db = state.application().db();
    let sources = erp_runtime::notification_sources::sources(&db, &state.application().notifications());
    state.notification_feed.start(db, sources, state.tasks())?;
    let ProcessServices { suppliers, resource_grants, approval_runtime, .. } = services;
    let app = routes::create(state.clone(), suppliers.clone(), resource_grants, approval_runtime);
    let (stop, receive) = oneshot::channel::<()>();
    let http = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            let _ = receive.await;
        });
    let mut server = tokio::spawn(async move { http.await });
    info!(port, "Web API 已启动");
    let result = tokio::select! {
        _ = erp_runtime::shutdown_signal() => None,
        result = &mut server => Some(result),
    };
    state.notification_feed.stop();
    let _ = stop.send(());
    erp_runtime::drain(async {
        let result = match result {
            Some(result) => result,
            None => server.await,
        };
        tokio::join!(state.tasks().drain(), async {
            if suppliers.shutdown_jd_vop_authorization().await.is_err() {
                warn!("京东授权任务退出状态待核实，请查询原授权记录");
            }
        });
        result??;
        Ok(())
    })
    .await
}

// 初始化身份基础，按需引导管理员并同步内建公司。
async fn initialize_identity(state: &Application, admin_password: Option<&str>) -> Result<()> {
    erp_identity::ensure_root_role(&state.rbac()).await?;
    ensure_identity_foundation(&state.rbac()).await?;
    bootstrap_initial_admin(state, admin_password).await?;
    let changed = erp_master_data::party_wiring::party_service(state.db(), state.authorization())
        .sync_builtin_companies(state.sensitive_data())
        .await?;
    info!(changed, "内建公司主体同步完成");
    Ok(())
}

// API 完成角色初始化后，只有配置初始密码才尝试补建 `admin` 并绑定 root；不会覆盖现有密码。同名非系统账号、非法密码或写库失败时返回错误。
async fn bootstrap_initial_admin(state: &Application, password: Option<&str>) -> Result<()> {
    let Some(password) = password else {
        return Ok(());
    };
    AdminService::new(state.db(), state.rbac())
        .bootstrap_super_admin_if_absent(InitializeSuperAdminParams::new(
            INITIAL_ADMIN_ACCOUNT,
            password,
            INITIAL_ADMIN_NAME,
        ))
        .await?;
    Ok(())
}
