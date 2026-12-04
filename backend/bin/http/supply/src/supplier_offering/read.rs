//! 供给资料与历史条款的只读 HTTP 适配。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Query;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_supplier::supplier_center::offering::SupplierOfferingView;
use erp_read_supplier::supplier_center::{MongoOfferingProcurementOwners, SupplierOfferingReadService};
use erp_supply::dto::offering_history::{OfferingHistoryPage, OfferingHistoryParams};
use erp_supply::{OfferingAccess, SupplierOfferingService};

use super::can_view_costs;

/// 查询供给资料，复用列表动作和供给自身的数据范围。
/// 返回已按权限脱敏的当前供给资料。
/// 无动作权限返回 Forbidden；越权对象与缺失对象返回 NotFound。
pub async fn detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<SupplierOfferingView> {
    let mut view = SupplierOfferingReadService::new(
        state.application().db(),
        OfferingAccess::new(state.application().db(), state.application().authorization()),
        MongoOfferingProcurementOwners::shared(state.application().db()),
    )
    .detail(&id, &actor)
    .await?;
    if !can_view_costs(&state, &actor).await? {
        view.redact_costs();
    }
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询供给历史条款，每次重新校验对象范围与成本权限。
/// 返回脱敏后的条款历史页，不包含实时可供数量。
/// 游标非法、权限不足、对象不可见或存储失败时返回统一错误。
pub async fn history(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<OfferingHistoryParams>,
) -> Result<OfferingHistoryPage> {
    let mut page = SupplierOfferingService::new(state.application().db())
        .with_data_scope(OfferingAccess::new(state.application().db(), state.application().authorization()))
        .history(&id, params, &actor)
        .await?;
    if !can_view_costs(&state, &actor).await? {
        for item in &mut page.items {
            item.redact_costs();
        }
    }
    Ok(ApiResponse::ok_with_data(page))
}
