//! 两个服务进程共用的信号和排空预算。
use std::time::Duration;

use tracing::{info, warn};

use super::Result;

/// 在同一个 60 秒预算内等待进程的在途工作排空。
pub async fn drain(work: impl Future<Output = Result<()>>) -> Result<()> {
    match tokio::time::timeout(Duration::from_secs(60), work).await {
        Ok(result) => result,
        Err(_) => {
            warn!("进程排空超过 60 秒，未完成任务保留原状态恢复或核实");
            Err("进程排空超时".into())
        },
    }
}

/// 等待运行环境的停止信号，供服务进入统一的有界停机流程；Unix 环境兼容 SIGTERM 和 Ctrl-C。
pub async fn shutdown_signal() {
    #[cfg(unix)]
    wait_for_unix_shutdown().await;
    #[cfg(not(unix))]
    wait_for_ctrl_c().await;
    info!("Shutdown signal received");
}
// 等待跨平台 Ctrl-C；若处理器注册失败，记日志并结束等待，让进程进入安全关闭流程。
async fn wait_for_ctrl_c() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        warn!(%error, "Failed to install Ctrl-C signal handler");
    }
}

// 在 Unix 上同时等待 SIGTERM 与 Ctrl-C，以兼容容器停止和本地退出；SIGTERM 注册失败时继续等 Ctrl-C。
#[cfg(unix)]
async fn wait_for_unix_shutdown() {
    let terminate = async {
        let Ok(mut signal) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) else {
            warn!("Failed to install SIGTERM signal handler");
            std::future::pending::<()>().await;
            return;
        };
        signal.recv().await;
    };

    tokio::select! {
        _ = wait_for_ctrl_c() => {}
        _ = terminate => {}
    }
}
