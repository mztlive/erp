//! API 供应商批量入库作业的协议适配。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_supplier_catalog::supplier_catalog_adoption::{
    BatchSubmissionView, BatchVersionRequest, BatchView, CreateBatchRequest, SaveBatchRequest,
    SubmitBatchRequest,
};
use erp_supplier_wiring::SupplierWiring;
use erp_supply::catalog_adoption::{
    BatchHistoryEntry, CatalogAdoptionBatch, PreparationAction, SelectionView,
};
use serde::Deserialize;

/// 冻结明确勾选或全部筛选结果，并创建可恢复作业。
/// 服务端保存的固定成员及批次状态。
/// 权限、供应商范围、连接或选择范围不合法时拒绝。
pub async fn create(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(connection): Path<String>,
    Json(request): Json<CreateBatchRequest>,
) -> Result<BatchView> {
    let batch = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .create_batch(&connection, request, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(batch))
}

/// 读取当前操作人最近保存的批次，重新校验连接所属供应商范围。
/// 可重新打开的最近批次及执行、待处理、草稿或完成状态。
/// 权限已变更、连接不存在或超出供应商范围时拒绝。
pub async fn list(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(connection): Path<String>,
) -> Result<Vec<BatchHistoryEntry>> {
    let batches = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .batches(&connection, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(batches))
}

/// 根据当前权限和数据范围读取草稿或执行结果。
/// 已保存输入、逐项结果及互斥汇总。
/// 批次不存在、权限已变更或超出数据范围时拒绝。
pub async fn detail(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
) -> Result<BatchView> {
    let view = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .batch(&connection, &batch, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 保存规则、补值、单项例外和排除项，使受影响预览失效。
/// 已持久化草稿和新版本。
/// 版本冲突、已冻结执行范围或非法字段时拒绝。
pub async fn save(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
    Json(request): Json<SaveBatchRequest>,
) -> Result<BatchView> {
    let view = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .save_batch(&connection, &batch, request, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 由服务器重新匹配、计算并保存确认预览。
/// 逐项匹配、最终价格、待补原因和就绪范围。
/// 无权限、版本冲突或连接不可用时拒绝。
pub async fn preview(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
    Json(request): Json<BatchVersionRequest>,
) -> Result<BatchView> {
    let view = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .preview_batch(&connection, &batch, request, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 冻结明确确认的就绪行，交由统一后台执行器持续处理。
/// 已保存确认记录的批次；逐项执行结果通过查询恢复。
/// 空提交、异常行、过期预览或未确认价格提示时拒绝。
pub async fn submit(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
    Json(request): Json<SubmitBatchRequest>,
) -> Result<BatchView> {
    let view = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .submit_batch(&connection, &batch, request, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询原操作回执，未知结果不得作为明确失败直接重放。
/// 核实后的原操作结果及仍需核实项。
/// 无权限、越数据范围或原回执不一致时拒绝。
pub async fn reconcile(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
) -> Result<BatchView> {
    let view = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .reconcile_batch(&connection, &batch, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查证原确认；未受理时封存原操作，防止迟到请求执行。
/// 确定的受理结果及当前批次，不触发商品入库。
/// 越权、原确认不符、数据库冲突或结果未知时拒绝解除待核实。
pub async fn submission_result(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
    Json(request): Json<SubmitBatchRequest>,
) -> Result<BatchSubmissionView> {
    let result = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .query_batch_submission(&connection, &batch, request, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(result))
}

/// 读取商品库选择所需身份与展示字段。
/// 不含全量草稿载荷的选择集合。
/// 未准备完成、越权或批次不存在时拒绝。
pub async fn selection(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
) -> Result<SelectionView> {
    let view = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .batch_selection_view(&connection, &batch, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 对准备任务的明确控制载荷。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparationRequest {
    pub action: PreparationAction,
}

/// 只返回准备摘要，不加载全批成员。
/// 批次身份、准备状态及已提交数量。
/// 越权或批次不存在时拒绝。
pub async fn preparation(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
) -> Result<CatalogAdoptionBatch> {
    let batch = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .preparation_batch(&connection, &batch, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(batch))
}

/// 重试保留原范围，取消停止后续准备。
/// 路径指定连接与批次，载荷仅含动作。
/// 操作后的准备摘要。
/// 越权、状态或并发冲突时拒绝。
pub async fn control_preparation(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
    Json(request): Json<PreparationRequest>,
) -> Result<CatalogAdoptionBatch> {
    let batch = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .control_preparation(&connection, &batch, request.action, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(batch))
}

/// 失败处理的恢复动作；任务身份防止旧页面覆盖后续操作。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkControlRequest {
    pub work_id: String,
    pub retry: bool,
}

/// 恢复原保存/核对任务，或结束尚未产生部分保存的失败任务。
/// 路径、原任务身份及认证用户。
/// 最新批次摘要。
/// 越权、任务变化或试图丢弃部分保存时拒绝。
pub async fn control_work(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((connection, batch)): Path<(String, String)>,
    Json(request): Json<WorkControlRequest>,
) -> Result<BatchView> {
    let result = suppliers
        .services(state.application())
        .supplier_catalog_adoption_process()?
        .control_batch_work(&connection, &batch, &request.work_id, request.retry, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(result))
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::extract::FromRequest;
    use axum::http::{Request, StatusCode};
    use axum::response::IntoResponse;
    use serde_json::{Value, json};

    use super::*;

    fn request(value: Value) -> Request<Body> {
        Request::builder()
            .header("content-type", "application/json")
            .body(Body::from(value.to_string()))
            .unwrap()
    }

    #[tokio::test]
    async fn selection_requires_operation_identity_and_preparation_accepts_only_control_actions() {
        assert!(Json::<CreateBatchRequest>::from_request(request(json!({"filter":{}})), &()).await.is_err());
        assert!(
            Json::<CreateBatchRequest>::from_request(
                request(json!({"idempotency_key":"selection", "filter":{}})),
                &()
            )
            .await
            .is_ok()
        );
        for action in ["RETRY", "CANCEL"] {
            assert!(
                Json::<PreparationRequest>::from_request(request(json!({"action":action})), &())
                    .await
                    .is_ok()
            );
        }
        for value in [
            json!({"action":"COMPLETE"}),
            json!({"action":"RETRY", "completed":100}),
            json!({"action":"CANCEL", "item_ids":["other"]}),
        ] {
            assert!(Json::<PreparationRequest>::from_request(request(value), &()).await.is_err());
        }
    }

    #[tokio::test]
    async fn batch_pricing_requires_decimal_strings_and_rejects_forced_targets() {
        let body = json!({"expected_version":1,"rules":{
            "mode":"SEPARATE", "dropship":{"method":"PERCENTAGE","value":"15"},
            "bulk":{"method":"FIXED","value":"110.00"},"minimum_quantity":"10"
        }});
        assert!(Json::<SaveBatchRequest>::from_request(request(body.clone()), &()).await.is_ok());
        let mut numeric = body.clone();
        numeric["rules"]["dropship"]["value"] = json!(15);
        assert!(Json::<SaveBatchRequest>::from_request(request(numeric), &()).await.is_err());
        let mut forced = body;
        forced["items"] = json!([{"item_id":"source","sku_id":"forced"}]);
        assert!(Json::<SaveBatchRequest>::from_request(request(forced), &()).await.is_err());
    }

    #[tokio::test]
    async fn item_adjustment_distinguishes_clear_and_keep_without_accepting_value_origins() {
        let body = json!({"expected_version":2,"items":[{
            "item_id":"source", "sales_edit":{
                "dropship":{"action":"SET","value":"118.00"},
                "bulk":{"action":"KEEP"},"market_price":{"action":"CLEAR"}
            },"delivery_template_id":{"action":"CLEAR"}
        }]});
        assert!(Json::<SaveBatchRequest>::from_request(request(body.clone()), &()).await.is_ok());
        let mut forged = body;
        forged["items"][0]["sales_edit"]["dropship"]["origin"] = json!("SOURCE");
        assert!(Json::<SaveBatchRequest>::from_request(request(forged), &()).await.is_err());
    }

    #[tokio::test]
    async fn confirmation_accepts_only_identity_and_explicit_reviewed_scope() {
        let body = json!({"expected_version":3,"preview_version":3,
            "item_ids":["first","second"],"idempotency_key":"confirmed-operation"});
        let Json(decoded) =
            Json::<SubmitBatchRequest>::from_request(request(body.clone()), &()).await.unwrap();
        assert_eq!(decoded.item_ids, ["first", "second"]);
        let mut stale_price = body;
        stale_price["sales_prices"] = json!({"sales_visible_price_gross":"0.00"});
        assert!(Json::<SubmitBatchRequest>::from_request(request(stale_price), &()).await.is_err());
    }

    #[tokio::test]
    async fn batch_pricing_accepts_incomplete_inactive_input_but_rejects_invalid_active_prices() {
        let mut payload = json!({
            "expected_version":1,
            "rules":{"mode":"SAME","rule":{"method":"FIXED","value":"200"},"minimum_quantity":"100"},
            "inactive_pricing":{
                "mode":"SEPARATE",
                "dropship":{"method":"FIXED","value":"200"},
                "bulk":{"method":"PERCENTAGE","value":""},
                "minimum_quantity":""
            },
            "step":"DETAILS"
        });
        let request = |body: String| {
            Request::builder().header("content-type", "application/json").body(Body::from(body)).unwrap()
        };
        let decoded =
            Json::<SaveBatchRequest>::from_request(request(payload.to_string()), &()).await.unwrap().0;
        assert_eq!(decoded.step.as_deref(), Some("DETAILS"));
        assert!(decoded.inactive_pricing.is_some());

        for invalid in [json!(""), json!("200.001"), json!(200)] {
            payload["rules"]["rule"]["value"] = invalid;
            let response = Json::<SaveBatchRequest>::from_request(request(payload.to_string()), &())
                .await
                .unwrap_err()
                .into_response();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["code"], "REQUEST_FIELD_INVALID");
            assert!(body["fieldErrors"]["rules"].is_string());
        }
    }
}
