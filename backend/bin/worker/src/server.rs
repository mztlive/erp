//! Worker 调度、意外退出监督与有界排空。
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use config::XxlJobConfig;
use erp_app::Application;
use erp_resource_grants::ResourceGrantRuntime;
use erp_runtime::Result;
use erp_supplier_wiring::SupplierWiring;
use tokio::sync::oneshot;
use tracing::info;

use crate::{Workers, errors};

/// 在基础资源连接前校验调度配置，然后启动 Worker。
pub async fn run() -> Result<()> {
    let (_tracing, cfg) = erp_runtime::load("erp-worker").await?;
    let config = cfg.snapshot();
    require_scheduler(config.xxl_job.as_ref())?;
    let (state, suppliers, resource_grants) = erp_runtime::connect(cfg, &config).await?;
    erp_runtime::serve(state, &config, async move |state, port| {
        serve(state, port, suppliers, resource_grants).await
    })
    .await
}

fn require_scheduler(scheduler: Option<&XxlJobConfig>) -> Result<()> {
    scheduler.ok_or(errors::SCHEDULER_CONFIGURATION_MISSING)?;
    Ok(())
}

async fn serve(
    state: Application,
    port: u16,
    suppliers: SupplierWiring,
    resource_grants: ResourceGrantRuntime,
) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    let readiness = Arc::new(AtomicBool::new(true));
    let workers = Workers::start(state, suppliers, resource_grants).await?;
    let app = probes(readiness.clone()).merge(workers.scheduler_routes());
    let (stop, receive) = oneshot::channel::<()>();
    let http = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            let _ = receive.await;
        });
    let mut server = tokio::spawn(async move { http.await });
    info!(port, "Worker 已启动");
    let (failed, result) = tokio::select! {
        _ = erp_runtime::shutdown_signal() => (false, None),
        _ = workers.failed() => (true, None),
        result = &mut server => (false, Some(result)),
    };
    readiness.store(false, Ordering::Release);
    workers.request_stop();
    let _ = stop.send(());
    erp_runtime::drain(async {
        let (_, http) = tokio::join!(workers.drain(), async {
            match result {
                Some(result) => result,
                None => server.await,
            }
        });
        http??;
        Ok(())
    })
    .await?;
    if failed {
        return Err(errors::BACKGROUND_LOOP_EXITED.into());
    }
    Ok(())
}

// 装配 Worker 存活和就绪探针；进入排空时 `/ready` 返回 503，探针不代表 XXL 注册成功或业务无积压。
fn probes(ready: Arc<AtomicBool>) -> Router {
    Router::new().route("/health", get(|| async { StatusCode::OK })).route(
        "/ready",
        get(move || {
            let ready = ready.clone();
            async move {
                if ready.load(Ordering::Acquire) { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE }
            }
        }),
    )
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    use super::*;

    #[test]
    fn worker_requires_scheduler_before_infrastructure_startup() {
        assert_eq!(require_scheduler(None).unwrap_err().to_string(), "Worker 必须配置 [xxl_job]");
    }

    #[tokio::test]
    async fn worker_only_serves_probes_and_closes_readiness_on_shutdown() {
        let ready = Arc::new(AtomicBool::new(true));
        let app = probes(ready.clone());
        for (path, expected) in [
            ("/health", StatusCode::OK),
            ("/ready", StatusCode::OK),
            ("/admin/background-jobs", StatusCode::NOT_FOUND),
            ("/login", StatusCode::NOT_FOUND),
        ] {
            let response =
                app.clone().oneshot(Request::builder().uri(path).body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), expected);
        }
        ready.store(false, Ordering::Release);
        let response =
            app.oneshot(Request::builder().uri("/ready").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
