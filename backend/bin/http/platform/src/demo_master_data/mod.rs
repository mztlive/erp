//! 演示主数据接口。

mod wiring;

use application_core::AuditActor;
use axum::extract::{Extension, State};
pub use erp_demo_data::demo_master_data::ensure_indexes;
use erp_demo_data::demo_master_data::{
    ApplyDemoMasterDataRequest, DemoChunkReport, DemoFoundationReport, DemoResetReport, DemoStatus,
};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;

/// 查看演示主数据是否开放，以及各类还剩多少。
/// 返回计划数量和当前数量。
pub async fn demo_master_data_status(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
) -> Result<DemoStatus> {
    let status = wiring::demo_master_data_process(state.application()).status(&actor).await?;
    Ok(ApiResponse::ok_with_data(status))
}

/// 补齐演示用的岗位账号、尚未发布的审批流程，以及缺失的默认责任规则。
/// 返回新建和已存在的数量。已有账号不改密码，但姓名会同步为演示人名。已启用的默认责任规则保留现有负责人。
/// 演示功能未开放、授权不足或基础数据准备失败时返回错误。
pub async fn demo_master_data_foundation(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
) -> Result<DemoFoundationReport> {
    let report = wiring::demo_master_data_process(state.application()).ensure_foundation(&actor).await?;
    Ok(ApiResponse::ok_with_data(report))
}

/// 生成或恢复下一批演示主数据。
/// 返回本批写入结果。
pub async fn demo_master_data_apply(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<ApplyDemoMasterDataRequest>,
) -> Result<DemoChunkReport> {
    let report =
        wiring::demo_master_data_process(state.application()).apply_chunk(&actor, req.cursor).await?;
    Ok(ApiResponse::ok_with_data(report))
}

/// 一次清空数据库，只保留 admin 账号和必要超管授权。
/// 返回事务删除的文档总数。
/// 非 admin 超管、环境未开放或事务失败时拒绝清空。
pub async fn demo_master_data_remove(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
) -> Result<DemoResetReport> {
    let report = wiring::demo_master_data_process(state.application()).reset_database(&actor).await?;
    tracing::warn!(
        account = actor.account(),
        actor_id = actor.id(),
        deleted_documents = report.deleted_documents,
        "demo database reset committed; only admin authorization retained"
    );
    Ok(ApiResponse::ok_with_data(report))
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use serde_json::{Value, json};

    use super::*;

    #[tokio::test]
    async fn reset_response_is_a_single_completed_database_operation() {
        for deleted_documents in [0, 1024] {
            let response = ApiResponse::ok_with_data(DemoResetReport { deleted_documents }).into_response();
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let value: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(value["success"], true);
            assert_eq!(value["data"], json!({"deleted_documents": deleted_documents}));
        }
    }
}
