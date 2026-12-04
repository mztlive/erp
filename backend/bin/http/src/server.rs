//! 业务 HTTP 进程启动和请求排空。
use std::net::SocketAddr;

use config::Config;
use erp_app::Application;
use erp_identity::service::iam::ensure_identity_foundation;
use erp_identity::{AdminService, InitializeSuperAdminParams};
use erp_resource_grants::ResourceGrantRuntime;
use erp_runtime::Result;
use erp_supplier_wiring::SupplierWiring;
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
    let (state, suppliers, resource_grants) = erp_runtime::connect(cfg, &config).await?;
    initialize_identity(&state, &config).await?;
    erp_runtime::serve(state, &config, async move |state, port| {
        serve(state, port, suppliers, resource_grants).await
    })
    .await
}

async fn serve(
    state: Application,
    port: u16,
    suppliers: SupplierWiring,
    resource_grants: ResourceGrantRuntime,
) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    let state = HttpState::from_application(state);
    let db = state.application().db();
    let sources = erp_runtime::notification_sources::sources(&db, &state.application().notifications());
    state.notification_feed.start(db, sources, state.tasks())?;
    let app = routes::create(state.clone(), suppliers.clone(), resource_grants);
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

// 在 API 启动阶段初始化 root 与身份基础数据，按需引导管理员并同步内建公司；Worker 不重复这些操作。
async fn initialize_identity(state: &Application, config: &Config) -> Result<()> {
    erp_identity::ensure_root_role(&state.rbac()).await?;
    ensure_identity_foundation(&state.rbac()).await?;
    bootstrap_initial_admin(state, config.bootstrap.initial_admin_password()).await?;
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
