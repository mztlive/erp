//! 业务 HTTP 进程启动和请求排空。
use std::net::SocketAddr;

use config::Config;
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

/// 在独立的集成测试 MongoDB 副本集上装配生产 HTTP 路由，无需启动监听和进程级后台服务。
#[cfg(feature = "integration-test")]
pub async fn integration_router(
    mongo_uri: &str,
    db_name: &str,
    admin_password: &str,
) -> Result<axum::Router> {
    integration_router_with_indexes(mongo_uri, db_name, admin_password, true).await
}

/// 在已建立当前版本索引的隔离测试库上装配生产 HTTP 路由并初始化身份数据。
#[cfg(feature = "integration-test")]
pub async fn integration_router_preindexed(
    mongo_uri: &str,
    db_name: &str,
    admin_password: &str,
) -> Result<axum::Router> {
    integration_router_with_indexes(mongo_uri, db_name, admin_password, false).await
}

#[cfg(feature = "integration-test")]
async fn integration_router_with_indexes(
    mongo_uri: &str,
    db_name: &str,
    admin_password: &str,
    create_indexes: bool,
) -> Result<axum::Router> {
    use std::time::Instant;

    use config::{AppConfig, DatabaseConfig, S3Config, SafeConfig};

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

    let config = Config {
        xxl_job: None,
        app: AppConfig { port: 0, secret: format!("erp-it-in-process-jwt-signing-key:{admin_password}") },
        database: DatabaseConfig { uri: mongo_uri.to_owned(), db_name: db_name.to_owned() },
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
    let phase = Instant::now();
    let cfg = SafeConfig::new(config.clone());
    let (state, services) = if create_indexes {
        erp_runtime::connect(cfg, &config).await?
    } else {
        erp_runtime::connect_preindexed(cfg, &config).await?
    };
    let runtime = phase.elapsed().as_secs_f64();
    let phase = Instant::now();
    if create_indexes {
        erp_http_platform::demo_master_data::ensure_indexes(&state.db()).await?;
    }
    let demo_indexes = phase.elapsed().as_secs_f64();
    let phase = Instant::now();
    initialize_identity(&state, Some(admin_password)).await?;
    let identity_seed = phase.elapsed().as_secs_f64();
    eprintln!(
        "app_db={db_name} app_runtime_seconds={runtime:.3} app_demo_indexes_seconds={demo_indexes:.3} app_identity_seed_seconds={identity_seed:.3}"
    );
    let ProcessServices { suppliers, resource_grants, approval_runtime, .. } = services;
    Ok(routes::create(HttpState::from_application(state), suppliers, resource_grants, approval_runtime))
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
