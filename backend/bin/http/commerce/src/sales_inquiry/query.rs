//! 销售、采购分别使用独立白名单响应，不提供共享完整实体入口。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_catalog::catalog_center::CatalogCenterReadService;
use erp_read_catalog::catalog_center::inquiry_template::{
    InquiryTemplateProduct, InquiryTemplateProductsRequest,
};
use erp_read_sales::inquiry::{
    InquiryListParams, InquiryListView, InquiryReadService, InquiryTaskParams, ProcurementInquiryDetail,
};
use erp_sales::dto::sales_inquiry::InquirySalesView;
use erp_supply::inquiry::InquiryQuote;

fn service(state: &HttpState) -> InquiryReadService {
    InquiryReadService::new(state.application().db(), state.application().authorization())
}

/// 按请求条件查询销售询价列表。
/// `state` 为应用，`actor` 为认证账号，其余参数限定当前对象或分页。
/// 返回本视图允许读取的独立响应。
/// 无权限、对象不可见、任务责任失效、参数或范围版本变化时拒绝。
pub async fn sales_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<InquiryListParams>,
) -> Result<InquiryListView<InquirySalesView>> {
    Ok(ApiResponse::ok_with_data(service(&state).sales_list(&actor, &params).await?))
}

/// 读取销售询价详情。
/// `state` 为应用，`actor` 为认证账号，其余参数限定当前对象或分页。
/// 返回本视图允许读取的独立响应。
/// 无权限、对象不可见、任务责任失效、参数或范围版本变化时拒绝。
pub async fn sales_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<InquirySalesView> {
    Ok(ApiResponse::ok_with_data(service(&state).sales_detail(&actor, &id).await?))
}

/// 查询当前采购询价任务。
/// `state` 为应用，`actor` 为认证账号，其余参数限定当前对象或分页。
/// 返回本视图允许读取的独立响应。
/// 无权限、对象不可见、任务责任失效、参数或范围版本变化时拒绝。
pub async fn procurement_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<InquiryListParams>,
) -> Result<InquiryListView<ProcurementInquiryDetail>> {
    Ok(ApiResponse::ok_with_data(service(&state).procurement_list(&actor, &params).await?))
}

/// 读取当前采购询价责任资料。
/// `state` 为应用，`actor` 为认证账号，其余参数限定当前对象或分页。
/// 返回本视图允许读取的独立响应。
/// 无权限、对象不可见、任务责任失效、参数或范围版本变化时拒绝。
pub async fn procurement_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<InquiryTaskParams>,
) -> Result<ProcurementInquiryDetail> {
    Ok(ApiResponse::ok_with_data(service(&state).procurement_detail(&actor, &id, &params.task_id).await?))
}

/// 读取当前责任行内部报价。
/// `state` 为应用，`actor` 为认证账号，其余参数限定当前对象或分页。
/// 返回本视图允许读取的独立响应。
/// 无权限、对象不可见、任务责任失效、参数或范围版本变化时拒绝。
pub async fn procurement_internal_quotes(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<InquiryTaskParams>,
) -> Result<Vec<InquiryQuote>> {
    Ok(ApiResponse::ok_with_data(service(&state).internal_quotes(&actor, &id, &params.task_id).await?))
}

/// 重验客户模板商品资格。
/// `state` 为应用，`actor` 为认证账号，其余参数限定当前对象或分页。
/// 返回本视图允许读取的独立响应。
/// 无权限、对象不可见、任务责任失效、参数或范围版本变化时拒绝。
pub async fn sales_template_products(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<InquiryTemplateProductsRequest>,
) -> Result<Vec<InquiryTemplateProduct>> {
    Ok(ApiResponse::ok_with_data(
        CatalogCenterReadService::scoped(state.application().db(), state.application().authorization())
            .template_products(&actor, &request.sku_ids)
            .await?,
    ))
}

#[cfg(test)]
mod tests {
    use erp_permissions as permissions;

    use super::*;
    #[test]
    fn procurement_list_accepts_only_known_task_filters() {
        for value in [r#"{}"#, r#"{"task_status":"open"}"#, r#"{"task_status":"completed"}"#] {
            assert!(serde_json::from_str::<InquiryListParams>(value).is_ok());
        }
        assert!(serde_json::from_str::<InquiryListParams>(r#"{"task_status":"closed"}"#).is_err());
        assert!(serde_json::from_str::<InquiryListParams>(r#"{"owner_user_id":"other"}"#).is_err());
    }
    #[test]
    fn sales_and_internal_quote_routes_use_independent_permissions() {
        assert_eq!(permissions::sales_inquiry::QUERY_SALES_DETAIL.to_string(), "sales_inquiry:detail");
        assert_eq!(
            permissions::sales_inquiry::QUERY_PROCUREMENT_DETAIL.to_string(),
            "procurement_inquiry:detail"
        );
        assert_eq!(
            permissions::sales_inquiry::QUERY_PROCUREMENT_INTERNAL_QUOTES.to_string(),
            "procurement_inquiry:internal_quote"
        );
    }
    #[test]
    fn procurement_detail_requires_explicit_task_and_rejects_payload_fields() {
        assert!(serde_json::from_str::<InquiryTaskParams>(r#"{}"#).is_err());
        assert!(serde_json::from_str::<InquiryTaskParams>(r#"{"task_id":"t","supplier_id":"s"}"#).is_err());
        assert!(serde_json::from_str::<InquiryTaskParams>(r#"{"task_id":"t"}"#).is_ok());
    }
    #[test]
    fn inquiry_list_params_accepts_page_size_sort_and_deadline_bucket_and_rejects_unknown() {
        use erp_read_sales::inquiry::{InquiryDeadlineBucket, InquiryListSort};

        let parsed: InquiryListParams = serde_json::from_str(
            r#"{"page":2,"page_size":50,"sort":"deadline_asc","deadline_bucket":"due_soon"}"#,
        )
        .unwrap();
        assert_eq!(parsed.page, Some(2));
        assert_eq!(parsed.page_size, Some(50));
        assert_eq!(parsed.sort, Some(InquiryListSort::DeadlineAsc));
        assert_eq!(parsed.deadline_bucket, Some(InquiryDeadlineBucket::DueSoon));

        for valid in [
            r#"{"sort":"created_desc"}"#,
            r#"{"sort":"deadline_desc"}"#,
            r#"{"sort":"updated_desc"}"#,
            r#"{"deadline_bucket":"overdue"}"#,
            r#"{"deadline_bucket":"unset"}"#,
        ] {
            assert!(serde_json::from_str::<InquiryListParams>(valid).is_ok());
        }

        for invalid in [
            r#"{"sort":"invalid_sort"}"#,
            r#"{"deadline_bucket":"next_year"}"#,
            r#"{"page_size":-1}"#,
            r#"{"unknown_field":"x"}"#,
        ] {
            assert!(serde_json::from_str::<InquiryListParams>(invalid).is_err());
        }
    }
}
