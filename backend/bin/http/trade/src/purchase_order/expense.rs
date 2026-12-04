//! 费用采购单创建与费用行确认发生的 HTTP 协议适配（§7.5.1）。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Multipart, Path, State};
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::handler::file_asset::{
    PendingAssetFile, delete_pending_asset_objects, extract_command_with_asset_files,
    should_compensate_pending_assets, store_pending_asset_files,
};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_procure_to_pay::procure_to_pay::PurchaseOrderProcess;
use erp_procure_to_pay::wiring::purchase_ports;
use erp_procurement::dto::purchase_order::{
    ConfirmExpenseOccurrenceRequest, ConfirmExpenseOccurrenceResult, CreateExpensePurchaseRequest,
    CreatePurchaseOrderResult,
};
use erp_read_sales_order::sales_center::expense_source::{
    ExpenseSourceDetail, ExpenseSourceList, ExpenseSourceParams, ExpenseSourceReadService,
};
use erp_support::SensitivityClass;

/// 查询费用采购可选的来源销售单。
/// `state` 为应用，`actor` 为当前账号，`params` 为搜索与分页。
/// 返回授权范围内的来源摘要。
/// 权限、参数或查询失败时返回错误。
pub async fn expense_sources(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<ExpenseSourceParams>,
) -> Result<ExpenseSourceList> {
    let view = ExpenseSourceReadService::new(state.application().db(), state.application().authorization())
        .list(&params, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 读取可归属费用的销售明细，将认证操作人与路径对象交给读模型校验。
/// `state` 为应用，`actor` 为当前账号，`id` 为来源销售单。
/// 返回来源摘要和当前可选明细。
/// 来源无权访问、状态不适用或读取失败时返回错误。
pub async fn expense_source_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<ExpenseSourceDetail> {
    let view = ExpenseSourceReadService::new(state.application().db(), state.application().authorization())
        .detail(&id, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 从已生效销售单追加费用采购单并提交审批。
/// `id` 为来源销售单，`req` 为收款供应商、付款条件、费用行与幂等键。
/// 返回已提交审批的采购单结果。
/// 业务校验、审批绑定或写入失败时返回错误。
pub async fn expense_purchase_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CreateExpensePurchaseRequest>,
) -> Result<CreatePurchaseOrderResult> {
    let view = PurchaseOrderProcess::new(
        state.application().db(),
        state.application().authorization(),
        purchase_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .create_expense_purchase(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 确认采购单上的一条费用行已发生，形成实际发生成本。
///
/// 命令与凭证一次 multipart 提交：`command` 为 JSON，凭证字段名须与
/// `evidence_attachment_id` 的 `pending-file:` 临时引用一致。
/// `multipart` 为确认命令与凭证文件。
/// 返回费用行身份与实际成本事实主键。
/// 凭证缺失或类型不符、业务校验或写入失败时返回错误。
pub async fn expense_occurrence_confirm(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path((id, expense_line_id)): Path<(String, String)>,
    mut multipart: Multipart,
) -> Result<ConfirmExpenseOccurrenceResult> {
    let process = PurchaseOrderProcess::new(
        state.application().db(),
        state.application().authorization(),
        purchase_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    );
    process.prepare_attachment_upload(&actor).await?;
    let (req, files) =
        extract_command_with_asset_files::<ConfirmExpenseOccurrenceRequest>(&mut multipart).await?;
    validate_expense_evidence(req.evidence_attachment_id.as_ref(), &files)?;
    let pending = store_pending_asset_files(&state, files, |_| SensitivityClass::Sensitive).await?;
    let result =
        process.confirm_expense_occurrence(&id, &expense_line_id, req, pending.clone(), &actor).await;
    match result {
        Ok(view) => Ok(ApiResponse::ok_with_data(view)),
        Err(error) => {
            if should_compensate_pending_assets(&error) {
                delete_pending_asset_objects(&state, &pending).await;
            }
            Err(error.into())
        },
    }
}

// 采购费用附件入库前，只接受一个与命令临时引用精确匹配的受控图片或 PDF。
fn validate_expense_evidence(reference: &str, files: &[PendingAssetFile]) -> std::result::Result<(), Error> {
    let [file] = files else {
        return Err(Error::expense_evidence_missing());
    };
    if !reference.starts_with("pending-file:") || file.reference != reference {
        return Err(Error::invalid_expense_evidence_reference());
    }
    if !matches!(
        file.file.content_type.as_str(),
        "image/jpeg" | "image/png" | "image/webp" | "application/pdf"
    ) {
        return Err(Error::unsupported_expense_evidence_type());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use erp_http_core::http::handler::file_asset::AssetFile;

    use super::*;

    #[test]
    fn expense_evidence_requires_one_matching_image_or_pdf() {
        let file = |reference: &str, content_type: &str| PendingAssetFile {
            reference: reference.into(),
            file: AssetFile { file_name: "e".into(), content_type: content_type.into(), content: vec![1] },
        };
        let reference = "pending-file:expense";
        assert!(validate_expense_evidence(reference, &[file(reference, "image/jpeg")]).is_ok());
        assert!(validate_expense_evidence(reference, &[]).is_err());
        assert!(validate_expense_evidence(reference, &[file(reference, "application/zip")]).is_err());
        assert!(validate_expense_evidence(reference, &[file("pending-file:x", "image/png")]).is_err());
    }
}
