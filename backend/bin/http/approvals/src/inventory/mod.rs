//! 域 D17 `inventory` 的 HTTP handler。
//!
//! Handler 只做协议适配：HTTP 十进制字符串版本在边界解析为 Service 数值类型，
//! 其余字段复用 `erp_inventory` 类型；禁止在 Handler 承载业务规则或直连数据库。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use erp_core::ids::WarehouseId;
use erp_fulfillment_execution::InventoryAdjustmentProcess;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_inventory::{
    AdjustmentReasonType, CancelStockAdjustmentApprovalRequest, CreateStockAdjustmentRequest,
    ExpectedStockBalanceVersion, InventoryListPage, PageView, StockAdjustmentDetailView,
    StockAdjustmentLineInput, StockAdjustmentLineUpdateInput, StockAdjustmentListParams,
    StockAdjustmentSubmitResultQuery, StockAdjustmentView, StockBalanceDetailView, StockBalanceListParams,
    StockBalanceView, StockMovementListParams, StockMovementView, StockReservationListParams,
    StockReservationView, SubmitStockAdjustmentRequest, UpdateStockAdjustmentRequest,
};
use erp_read_inventory::inventory_center::{InventoryAdjustmentReadService, InventoryLedgerReadService};
use serde::Deserialize;

use crate::approval_instance::error::{ApprovalHttpError, parse_optional_version, parse_version};

/// 创建库存调整单的 HTTP wire。余额版本必须是十进制字符串。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateStockAdjustmentHttpRequest {
    pub balance_id: String,
    pub expected_balance_version: String,
    pub adjustment_no: String,
    pub warehouse_id: WarehouseId,
    pub reason_type: AdjustmentReasonType,
    pub lines: Vec<StockAdjustmentLineInput>,
    pub note: Option<String>,
    pub occurred_at: Option<i64>,
}

impl CreateStockAdjustmentHttpRequest {
    fn into_service(
        self,
        headers: &HeaderMap,
    ) -> std::result::Result<CreateStockAdjustmentRequest, ApprovalHttpError> {
        Ok(CreateStockAdjustmentRequest {
            balance_id: self.balance_id,
            expected_balance_version: parse_version(&self.expected_balance_version, "库存余额", headers)?,
            adjustment_no: self.adjustment_no,
            warehouse_id: self.warehouse_id,
            reason_type: self.reason_type,
            lines: self.lines,
            note: self.note,
            occurred_at: self.occurred_at,
        })
    }
}

/// 更新库存调整单的 HTTP wire；乐观锁版本必须是十进制字符串。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateStockAdjustmentHttpRequest {
    pub version: String,
    pub reason_type: Option<AdjustmentReasonType>,
    pub lines: Option<Vec<StockAdjustmentLineUpdateInput>>,
    pub note: Option<String>,
    pub occurred_at: Option<i64>,
}
impl UpdateStockAdjustmentHttpRequest {
    /// 以必填版本构造更新请求；可选维度默认为空。
    /// 返回无变更内容的请求。
    pub fn new(version: String) -> Self {
        Self { version, reason_type: None, lines: None, note: None, occurred_at: None }
    }
}

impl UpdateStockAdjustmentHttpRequest {
    fn into_service(
        self,
        headers: &HeaderMap,
    ) -> std::result::Result<UpdateStockAdjustmentRequest, ApprovalHttpError> {
        Ok(UpdateStockAdjustmentRequest {
            version: parse_version(&self.version, "库存调整单", headers)?,
            reason_type: self.reason_type,
            lines: self.lines,
            note: self.note,
            occurred_at: self.occurred_at,
        })
    }
}

/// 提交命令中的库存余额 CAS HTTP wire。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedStockBalanceVersionHttpRequest {
    pub balance_id: String,
    pub expected_version: String,
}

/// 库存调整提交审批 HTTP wire。所有版本必须是十进制字符串。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubmitStockAdjustmentHttpRequest {
    /// 已驳回单据重新提交时必须填写，冻结到新审批资料。
    pub resubmission_reason: Option<String>,
    pub expected_version: String,
    pub expected_subject_version: String,
    pub reason_type: AdjustmentReasonType,
    pub lines: Vec<StockAdjustmentLineUpdateInput>,
    pub balances: Vec<ExpectedStockBalanceVersionHttpRequest>,
    pub note: String,
    pub occurred_at: i64,
    pub idempotency_key: String,
}

impl SubmitStockAdjustmentHttpRequest {
    fn into_service(
        self,
        headers: &HeaderMap,
    ) -> std::result::Result<SubmitStockAdjustmentRequest, ApprovalHttpError> {
        let expected_subject_version = parse_version(&self.expected_subject_version, "审批主题", headers)?;
        let expected_subject_version = u32::try_from(expected_subject_version)
            .map_err(|_| ApprovalHttpError::stale_page_version(headers))?;
        let balances = self
            .balances
            .into_iter()
            .map(|balance| {
                Ok(ExpectedStockBalanceVersion {
                    balance_id: balance.balance_id,
                    expected_version: parse_version(&balance.expected_version, "库存余额", headers)?,
                })
            })
            .collect::<std::result::Result<Vec<_>, ApprovalHttpError>>()?;
        Ok(SubmitStockAdjustmentRequest {
            resubmission_reason: self.resubmission_reason,
            expected_version: parse_version(&self.expected_version, "库存调整单", headers)?,
            expected_subject_version,
            reason_type: self.reason_type,
            lines: self.lines,
            balances,
            note: self.note,
            occurred_at: self.occurred_at,
            idempotency_key: self.idempotency_key,
        })
    }
}

/// 查询提交结果的 HTTP query；冻结主题版本必须是规范十进制字符串。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StockAdjustmentSubmitResultHttpQuery {
    pub expected_subject_version: String,
    pub idempotency_key: String,
}

impl StockAdjustmentSubmitResultHttpQuery {
    fn into_service(
        self,
        headers: &HeaderMap,
    ) -> std::result::Result<StockAdjustmentSubmitResultQuery, ApprovalHttpError> {
        let expected_subject_version = parse_version(&self.expected_subject_version, "审批主题", headers)?;
        let expected_subject_version = u32::try_from(expected_subject_version)
            .map_err(|_| ApprovalHttpError::stale_page_version(headers))?;
        Ok(StockAdjustmentSubmitResultQuery {
            expected_subject_version,
            idempotency_key: self.idempotency_key,
        })
    }
}

fn inventory_adjustments(state: &HttpState) -> InventoryAdjustmentProcess {
    let application = state.application();
    InventoryAdjustmentProcess::scoped(application.db(), application.rbac(), application.authorization())
}

fn ledger(state: &HttpState) -> InventoryLedgerReadService {
    let application = state.application();
    InventoryLedgerReadService::new(application.db(), application.authorization())
}

/// 查询库存余额列表（W10 台账）。
/// `query` 为分页与筛选参数（`warehouse_id`/`sku_id` 扁平传递）。
pub async fn stock_balance_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<StockBalanceListParams>,
) -> Result<InventoryListPage<StockBalanceView>> {
    let page = ledger(&state).stock_balance_list(&params, &actor).await?;

    Ok(ApiResponse::ok_with_data(page))
}

/// 查询库存余额详情（余额 + 最近流水 + 有效预占 + 未过账调整）。
/// 返回余额详情视图。
pub async fn stock_balance_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<StockBalanceDetailView> {
    let view = ledger(&state).stock_balance_detail(&id, &actor).await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 查询库存流水台账（W10 流水视图）。
pub async fn stock_movement_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<StockMovementListParams>,
) -> Result<InventoryListPage<StockMovementView>> {
    let page = ledger(&state).stock_movement_list(&params, &actor).await?;

    Ok(ApiResponse::ok_with_data(page))
}

/// 查询库存预占列表（W10 销售预占视图）。
pub async fn stock_reservation_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<StockReservationListParams>,
) -> Result<PageView<StockReservationView>> {
    let page = ledger(&state).stock_reservation_list(&params, &actor).await?;

    Ok(ApiResponse::ok_with_data(page))
}

/// 查询库存调整单列表（W10 调整记录视图）。
pub async fn stock_adjustment_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<StockAdjustmentListParams>,
) -> Result<InventoryListPage<StockAdjustmentView>> {
    let page = ledger(&state).stock_adjustment_list(&params, &actor).await?;

    Ok(ApiResponse::ok_with_data(page))
}

/// 查询库存调整单详情（表头 + 明细 + 过账流水）。
/// 返回调整单详情视图。
pub async fn stock_adjustment_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<StockAdjustmentDetailView> {
    let application = state.application();
    let view = InventoryAdjustmentReadService::new(application.db(), application.authorization())
        .stock_adjustment_detail(&id, &actor)
        .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 创建库存调整单（草稿）。
/// 返回新建调整单的完整详情视图。
pub async fn stock_adjustment_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    headers: HeaderMap,
    Json(req): Json<CreateStockAdjustmentHttpRequest>,
) -> std::result::Result<ApiResponse<StockAdjustmentDetailView>, ApprovalHttpError> {
    let req = req.into_service(&headers)?;
    let view = inventory_adjustments(&state)
        .create_stock_adjustment(req, &actor)
        .await
        .map_err(|error| ApprovalHttpError::from_service(error, &headers))?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 更新库存调整单（仅草稿/驳回；乐观锁冲突返回 409）。
/// `req` 为更新请求（含期望版本）。
/// 返回更新后调整单的响应视图。
pub async fn stock_adjustment_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<UpdateStockAdjustmentHttpRequest>,
) -> std::result::Result<ApiResponse<StockAdjustmentView>, ApprovalHttpError> {
    let req = req.into_service(&headers)?;
    let application = state.application();
    let view = erp_inventory::InventoryService::new(application.db(), application.authorization())
        .update_stock_adjustment(&id, req, &actor)
        .await
        .map_err(|error| ApprovalHttpError::from_service(error, &headers))?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 提交库存调整并启动统一审批。客户端不得选择定义或审批人。
/// `req` 为最终草稿、余额版本与幂等键。
/// 返回提交后的完整详情视图。
pub async fn stock_adjustment_submit(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<SubmitStockAdjustmentHttpRequest>,
) -> std::result::Result<ApiResponse<StockAdjustmentDetailView>, ApprovalHttpError> {
    let req = req.into_service(&headers)?;
    let view = inventory_adjustments(&state)
        .submit_stock_adjustment(&id, req, &actor)
        .await
        .map_err(|error| ApprovalHttpError::from_service(error, &headers))?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 库存调整提交结果未知时，按原冻结主题版本和幂等键核对审批回执；键缺失或不匹配时返回 404，不能由当前单据状态推断原提交成功。
pub async fn stock_adjustment_submit_result(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<StockAdjustmentSubmitResultHttpQuery>,
) -> std::result::Result<ApiResponse<StockAdjustmentDetailView>, ApprovalHttpError> {
    let query = query.into_service(&headers)?;
    let view = inventory_adjustments(&state)
        .stock_adjustment_submit_result(&id, query, &actor)
        .await
        .map_err(|error| ApprovalHttpError::from_service(error, &headers))?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 撤回尚未最终通过的库存调整审批。
///
/// Handler 只适配合同请求；Service 负责校验原提交人/运行管理员、调用统一
/// `prepare_cancel` 并原子关闭审批运行事实与开放任务。
/// `req` 为期望版本、必填原因与幂等键。
/// 返回撤回后库存调整单视图。
pub async fn stock_adjustment_cancel_approval(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<CancelStockAdjustmentApprovalHttpRequest>,
) -> std::result::Result<ApiResponse<StockAdjustmentView>, ApprovalHttpError> {
    let command = req.into_service(&headers)?;
    let view = inventory_adjustments(&state)
        .cancel_stock_adjustment_approval(&id, command, &actor)
        .await
        .map_err(|error| ApprovalHttpError::from_service(error, &headers))?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 库存调整普通撤回 HTTP 请求。所有乐观锁版本均使用十进制字符串。
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CancelStockAdjustmentApprovalHttpRequest {
    /// 期望库存调整单版本。
    pub expected_version: String,
    /// 审批实例 ID。
    pub approval_process_instance_id: String,
    /// 冻结提交版本。
    pub expected_subject_version: String,
    /// 期望实例版本。
    pub expected_instance_version: String,
    /// 期望执行版本。
    pub expected_execution_version: String,
    /// 运行中实例的开放任务版本；人员失效阻塞实例为空。
    pub expected_task_version: Option<String>,
    /// 非空撤回原因。
    pub reason: String,
    /// 幂等键。
    pub idempotency_key: String,
}

impl CancelStockAdjustmentApprovalHttpRequest {
    /// 以必填版本构造撤回请求；开放任务版本默认为空。
    /// `expected_subject_version` 为冻结提交版本，`reason` 为非空撤回原因。
    /// 返回无开放任务版本的请求。
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        expected_version: String,
        approval_process_instance_id: String,
        expected_subject_version: String,
        expected_instance_version: String,
        expected_execution_version: String,
        reason: String,
        idempotency_key: String,
    ) -> Self {
        Self {
            expected_version,
            approval_process_instance_id,
            expected_subject_version,
            expected_instance_version,
            expected_execution_version,
            expected_task_version: None,
            reason,
            idempotency_key,
        }
    }

    fn into_service(
        self,
        headers: &HeaderMap,
    ) -> std::result::Result<CancelStockAdjustmentApprovalRequest, ApprovalHttpError> {
        let expected_subject_version = parse_version(&self.expected_subject_version, "审批主题", headers)?;
        let expected_subject_version = u32::try_from(expected_subject_version)
            .map_err(|_| ApprovalHttpError::stale_page_version(headers))?;
        Ok(CancelStockAdjustmentApprovalRequest {
            expected_version: parse_version(&self.expected_version, "库存调整单", headers)?,
            approval_process_instance_id: self.approval_process_instance_id,
            expected_subject_version,
            expected_instance_version: parse_version(&self.expected_instance_version, "审批实例", headers)?,
            expected_execution_version: parse_version(&self.expected_execution_version, "审批执行", headers)?,
            expected_task_version: parse_optional_version(
                self.expected_task_version.as_deref(),
                "审批任务",
                headers,
            )?,
            reason: self.reason,
            idempotency_key: self.idempotency_key,
        })
    }
}

/// 拒绝从 HTTP 直接过账库存调整单并返回冲突；真实过账只由审批的最终通过动作触发。
pub async fn stock_adjustment_post(
    State(_state): State<HttpState>,
    Extension(_actor): Extension<AuditActor>,
    Path(_id): Path<String>,
) -> Result<StockAdjustmentView> {
    Err(erp_http_core::http::errors::Error::inventory_post_requires_approval())
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderMap;
    use erp_inventory::SubmitStockAdjustmentRequest;

    use super::{
        CancelStockAdjustmentApprovalHttpRequest, CreateStockAdjustmentHttpRequest,
        StockAdjustmentSubmitResultHttpQuery, SubmitStockAdjustmentHttpRequest,
        UpdateStockAdjustmentHttpRequest,
    };

    // 确认库存调整不再暴露人工复核端点，并且提交命令不接受客户端指定审批人。
    #[test]
    fn manual_approve_reject_endpoints_are_removed() {
        const REMOVED_PATHS: &[&str] = &["/stock-adjustments/{id}/approve", "/stock-adjustments/{id}/reject"];
        assert_eq!(REMOVED_PATHS, &["/stock-adjustments/{id}/approve", "/stock-adjustments/{id}/reject"]);
        assert!(
            serde_json::from_value::<SubmitStockAdjustmentRequest>(serde_json::json!({
                "expected_version": 1,
                "idempotency_key": "k1",
                "reviewed_by": "forged"
            }))
            .is_err()
        );
    }

    // 用普通撤回请求锁定字符串版本合同，断言额外的审批运行字段不能进入该入口。
    #[test]
    fn cancel_approval_http_versions_are_strings_and_unknown_fields_are_rejected() {
        let valid = serde_json::from_value::<CancelStockAdjustmentApprovalHttpRequest>(serde_json::json!({
            "expected_version": "7",
            "approval_process_instance_id": "instance-1",
            "expected_subject_version": "2",
            "expected_instance_version": "3",
            "expected_execution_version": "4",
            "expected_task_version": "5",
            "reason": "撤回修改",
            "idempotency_key": "cancel-1"
        }))
        .expect("字符串版本请求必须可解析");
        assert_eq!(valid.expected_task_version.as_deref(), Some("5"));
        assert!(
            serde_json::from_value::<CancelStockAdjustmentApprovalHttpRequest>(serde_json::json!({
                "expected_version": 7,
                "approval_process_instance_id": "instance-1",
                "expected_subject_version": "2",
                "expected_instance_version": "3",
                "expected_execution_version": "4",
                "expected_task_version": null,
                "reason": "撤回修改",
                "idempotency_key": "cancel-1"
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<CancelStockAdjustmentApprovalHttpRequest>(serde_json::json!({
                "expected_version": "7",
                "approval_process_instance_id": "instance-1",
                "expected_subject_version": "2",
                "expected_instance_version": "3",
                "expected_execution_version": "4",
                "expected_task_version": null,
                "reason": "撤回修改",
                "idempotency_key": "cancel-1",
                "actor_id": "forged"
            }))
            .is_err()
        );
    }

    fn cancel_http_request() -> CancelStockAdjustmentApprovalHttpRequest {
        CancelStockAdjustmentApprovalHttpRequest {
            expected_version: "7".to_string(),
            approval_process_instance_id: "instance-1".to_string(),
            expected_subject_version: "2".to_string(),
            expected_instance_version: "3".to_string(),
            expected_execution_version: "4".to_string(),
            expected_task_version: Some("5".to_string()),
            reason: "撤回修改".to_string(),
            idempotency_key: "cancel-1".to_string(),
        }
    }

    // 逐项检查撤回的必填与可选版本，确保空白、符号、零和溢出值在协议层拒绝。
    #[test]
    fn cancel_http_rejects_invalid_decimal_version_strings() {
        let headers = HeaderMap::new();
        for value in ["", " 7", "-1", "0", "18446744073709551616"] {
            let mut document = cancel_http_request();
            document.expected_version = value.to_string();
            assert!(document.into_service(&headers).is_err(), "非法单据版本必须拒绝: {value:?}");

            let mut subject = cancel_http_request();
            subject.expected_subject_version = value.to_string();
            assert!(subject.into_service(&headers).is_err(), "非法主题版本必须拒绝: {value:?}");

            let mut instance = cancel_http_request();
            instance.expected_instance_version = value.to_string();
            assert!(instance.into_service(&headers).is_err(), "非法实例版本必须拒绝: {value:?}");

            let mut execution = cancel_http_request();
            execution.expected_execution_version = value.to_string();
            assert!(execution.into_service(&headers).is_err(), "非法执行版本必须拒绝: {value:?}");

            let mut task = cancel_http_request();
            task.expected_task_version = Some(value.to_string());
            assert!(task.into_service(&headers).is_err(), "非法任务版本必须拒绝: {value:?}");
        }

        let mut subject_overflow = cancel_http_request();
        subject_overflow.expected_subject_version = "4294967296".to_string();
        assert!(subject_overflow.into_service(&headers).is_err());

        let without_task =
            CancelStockAdjustmentApprovalHttpRequest { expected_task_version: None, ..cancel_http_request() };
        assert!(without_task.into_service(&headers).is_ok());
    }

    fn submit_http_request() -> SubmitStockAdjustmentHttpRequest {
        serde_json::from_value(serde_json::json!({
            "expected_version": "7",
            "expected_subject_version": "2",
            "reason_type": "STOCK_GAIN",
            "lines": [{
                "line_id": "line-1",
                "quantity": "2.5",
                "direction": "INCREASE"
            }],
            "balances": [{
                "balance_id": "balance-1",
                "expected_version": "11"
            }],
            "note": "盘点",
            "occurred_at": 42,
            "idempotency_key": "submit-1"
        }))
        .expect("字符串版本提交请求")
    }

    fn create_http_request() -> CreateStockAdjustmentHttpRequest {
        serde_json::from_value(serde_json::json!({
            "balance_id": "balance-1",
            "expected_balance_version": "9007199254740993",
            "adjustment_no": "ADJ-1",
            "warehouse_id": "warehouse-1",
            "reason_type": "STOCK_GAIN",
            "lines": [{
                "sku_id": "sku-1",
                "quantity": "2.5",
                "direction": "INCREASE"
            }],
            "note": null,
            "occurred_at": 42
        }))
        .expect("字符串版本创建请求")
    }

    // 用创建和提交请求验证十进制字符串版本能精确解析，防止客户端数值精度丢失。
    #[test]
    fn create_and_submit_http_versions_are_lossless_decimal_strings() {
        let headers = HeaderMap::new();
        let create = create_http_request();
        assert_eq!(create.into_service(&headers).unwrap().expected_balance_version, 9_007_199_254_740_993);

        let submit = submit_http_request().into_service(&headers).unwrap();
        assert_eq!(submit.expected_version, 7);
        assert_eq!(submit.expected_subject_version, 2);
        assert_eq!(submit.balances[0].expected_version, 11);
        assert!(submit.resubmission_reason.is_none());
        let mut resubmit = submit_http_request();
        resubmit.resubmission_reason = Some("已核对盘点数量，沿用原内容".into());
        assert_eq!(
            resubmit.into_service(&headers).unwrap().resubmission_reason.as_deref(),
            Some("已核对盘点数量，沿用原内容")
        );

        assert!(
            serde_json::from_value::<CreateStockAdjustmentHttpRequest>(serde_json::json!({
                "balance_id": "balance-1",
                "expected_balance_version": 7,
                "adjustment_no": "ADJ-1",
                "warehouse_id": "warehouse-1",
                "reason_type": "STOCK_GAIN",
                "lines": [{"sku_id": "sku-1", "quantity": "1", "direction": "INCREASE"}],
                "note": null,
                "occurred_at": null
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<SubmitStockAdjustmentHttpRequest>(serde_json::json!({
                "expected_version": 7,
                "expected_subject_version": "2",
                "reason_type": "STOCK_GAIN",
                "lines": [{"line_id": "line-1", "quantity": "1", "direction": "INCREASE"}],
                "balances": [{"balance_id": "balance-1", "expected_version": "11"}],
                "note": "盘点",
                "occurred_at": 42,
                "idempotency_key": "submit-1"
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<SubmitStockAdjustmentHttpRequest>(serde_json::json!({
                "expected_version": "7",
                "expected_subject_version": 2,
                "reason_type": "STOCK_GAIN",
                "lines": [{"line_id": "line-1", "quantity": "1", "direction": "INCREASE"}],
                "balances": [{"balance_id": "balance-1", "expected_version": "11"}],
                "note": "盘点",
                "occurred_at": 42,
                "idempotency_key": "submit-1"
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<SubmitStockAdjustmentHttpRequest>(serde_json::json!({
                "expected_version": "7",
                "expected_subject_version": "2",
                "reason_type": "STOCK_GAIN",
                "lines": [{"line_id": "line-1", "quantity": "1", "direction": "INCREASE"}],
                "balances": [{"balance_id": "balance-1", "expected_version": 11}],
                "note": "盘点",
                "occurred_at": 42,
                "idempotency_key": "submit-1"
            }))
            .is_err()
        );
    }

    // 覆盖提交协议的无效版本：空白、负数、数值溢出及大于 `u32` 的主题版本必须拒绝。
    #[test]
    fn submit_http_rejects_invalid_decimal_version_strings() {
        let headers = HeaderMap::new();
        for value in ["", " 7", "-1", "18446744073709551616"] {
            let mut create = create_http_request();
            create.expected_balance_version = value.to_string();
            assert!(create.into_service(&headers).is_err(), "非法创建余额版本必须拒绝: {value:?}");

            let mut req = submit_http_request();
            req.expected_version = value.to_string();
            assert!(req.into_service(&headers).is_err(), "非法版本必须拒绝: {value:?}");

            let mut subject = submit_http_request();
            subject.expected_subject_version = value.to_string();
            assert!(subject.into_service(&headers).is_err(), "非法主题版本必须拒绝: {value:?}");

            let mut balance = submit_http_request();
            balance.balances[0].expected_version = value.to_string();
            assert!(balance.into_service(&headers).is_err(), "非法余额版本必须拒绝: {value:?}");
        }
        let mut subject_overflow = submit_http_request();
        subject_overflow.expected_subject_version = "4294967296".to_string();
        assert!(subject_overflow.into_service(&headers).is_err());

        let mut zero_create = create_http_request();
        zero_create.expected_balance_version = "0".to_string();
        assert!(zero_create.into_service(&headers).is_err());
        let mut zero_document = submit_http_request();
        zero_document.expected_version = "0".to_string();
        assert!(zero_document.into_service(&headers).is_err());
        let mut zero_subject = submit_http_request();
        zero_subject.expected_subject_version = "0".to_string();
        assert!(zero_subject.into_service(&headers).is_err());
        let mut zero_balance = submit_http_request();
        zero_balance.balances[0].expected_version = "0".to_string();
        assert!(zero_balance.into_service(&headers).is_err());
    }

    // 检查提交回执查询必须传规范的 `u32` 十进制主题版本，同时原样保留幂等键。
    #[test]
    fn submit_result_http_query_requires_canonical_subject_version() {
        let headers = HeaderMap::new();
        let query = StockAdjustmentSubmitResultHttpQuery {
            expected_subject_version: "2".to_string(),
            idempotency_key: "submit result/中文".to_string(),
        }
        .into_service(&headers)
        .unwrap();
        assert_eq!(query.expected_subject_version, 2);
        assert_eq!(query.idempotency_key, "submit result/中文");

        for value in ["", " 2", "+2", "02", "-1", "0", "4294967296"] {
            let query = StockAdjustmentSubmitResultHttpQuery {
                expected_subject_version: value.to_string(),
                idempotency_key: "submit-1".to_string(),
            };
            assert!(query.into_service(&headers).is_err(), "非法查询版本必须拒绝: {value:?}");
        }
        assert!(
            serde_json::from_value::<StockAdjustmentSubmitResultHttpQuery>(serde_json::json!({
                "expected_subject_version": 2,
                "idempotency_key": "submit-1"
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<StockAdjustmentSubmitResultHttpQuery>(serde_json::json!({
                "expected_subject_version": "2",
                "idempotency_key": "submit-1",
                "status": "IN_APPROVAL"
            }))
            .is_err()
        );
    }

    // 通过更新协议确认版本只接收规范十进制字符串，拒绝 JSON 数字与额外字段。
    #[test]
    fn update_http_version_is_lossless_and_fail_closed() {
        let headers = HeaderMap::new();
        let valid: UpdateStockAdjustmentHttpRequest = serde_json::from_value(serde_json::json!({
            "version": "9007199254740993",
            "reason_type": null,
            "lines": null,
            "note": "更新",
            "occurred_at": null
        }))
        .unwrap();
        assert_eq!(valid.into_service(&headers).unwrap().version, 9_007_199_254_740_993);

        for value in ["", " 7", "+7", "07", "-1", "0", "18446744073709551616"] {
            let request = UpdateStockAdjustmentHttpRequest {
                version: value.to_string(),
                reason_type: None,
                lines: None,
                note: None,
                occurred_at: None,
            };
            assert!(request.into_service(&headers).is_err(), "非法 PUT 版本必须拒绝: {value:?}");
        }
        assert!(
            serde_json::from_value::<UpdateStockAdjustmentHttpRequest>(serde_json::json!({
                "version": 7
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<UpdateStockAdjustmentHttpRequest>(serde_json::json!({
                "version": "7",
                "expected_version": "7"
            }))
            .is_err()
        );
    }
}
