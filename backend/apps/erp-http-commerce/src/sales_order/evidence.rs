//! 建单凭证下载在对象存储读取前后按来源销售单复验。
use std::result::Result;

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use axum::response::Response;
use erp_app::http::errors::Error;
use erp_app::http::handler::file_asset::{asset_download_response, read_asset, revalidate_asset};
use erp_app::http::state::HttpState;
use erp_read_sales_order::sales_center::order::SalesOrderReadService;

/// 下载来源销售单自身的建单凭证。
/// `order_id` / `asset_id` 为当前销售单及其建单凭证。
/// 返回经源对象及文件治理复验的 PDF 或图片内容。
/// 来源越权、关系变化、文件销毁或隔离时拒绝。
pub async fn sales_order_evidence_download(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path((order_id, asset_id)): Path<(String, String)>,
) -> Result<Response, Error> {
    let service = SalesOrderReadService::new(state.application().db(), state.application().authorization());
    let version = service.require_sales_evidence(&actor, &order_id, &asset_id).await?;
    let (view, bytes) = read_asset(&state, &actor, &asset_id).await?;
    let current = service.require_sales_evidence(&actor, &order_id, &asset_id).await?;
    if version != current {
        return Err(Error::sales_order_evidence_changed());
    }
    revalidate_asset(&state, &view).await?;
    asset_download_response(&view, bytes)
}
