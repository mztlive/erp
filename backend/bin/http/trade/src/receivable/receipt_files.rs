//! 回款草稿文件与登记命令共同提交。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Multipart, State};
use erp_file_assets::PendingFileAssets;
use erp_finance::dto::receivable::SaveCustomerReceiptDraftRequest;
use erp_finance_posting::finance_posting::receivable::ReceivableProcess;
use erp_finance_posting::wiring::receivable_posting_ports;
use erp_finance_posting::{FinanceAttachmentService, FinanceAttachmentUpload};
use erp_http_core::http::errors::Result;
use erp_http_core::http::handler::file_asset::{
    delete_pending_asset_objects, extract_command_with_asset_files, finish_asset_command,
    store_pending_asset_files,
};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_finance::finance::dto::CustomerReceiptView;
use erp_support::SensitivityClass;

/// 在登记回款草稿时上传文件，复用原登记权限与事务。
/// `state` 为应用状态，`actor` 为认证账号，`multipart` 为命令及其引用文件。
/// 原回款草稿登记视图。
/// 文件、业务或事务失败时拒绝；确定未消费的上传删除，未知提交保留。
pub async fn customer_receipt_save_with_files(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    mut multipart: Multipart,
) -> Result<CustomerReceiptView> {
    FinanceAttachmentService::new(state.application().db(), state.application().authorization())
        .prepare_attachment_upload(&actor, FinanceAttachmentUpload::CustomerReceipt)
        .await?;
    let (req, files) =
        extract_command_with_asset_files::<SaveCustomerReceiptDraftRequest>(&mut multipart).await?;
    let uploads = store_pending_asset_files(&state, files, |_| SensitivityClass::Sensitive).await?;
    let pending = match PendingFileAssets::prepare(uploads.clone(), &actor) {
        Ok(pending) => pending.shared(),
        Err(error) => {
            delete_pending_asset_objects(&state, &uploads).await;
            return Err(error.into());
        },
    };
    let outcome = ReceivableProcess::new(
        state.application().db(),
        receivable_posting_ports(
            state.application().db(),
            state.application().authorization(),
            state.application().return_finance(),
        ),
    )
    .save_customer_receipt_draft_with_assets(req, pending, &actor)
    .await;
    let result = finish_asset_command(&state, &uploads, outcome, |result| result.assets_committed).await?;
    Ok(ApiResponse::ok_with_data(result.view))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::FromRequest;
    use axum::http::Request;
    use erp_http_core::http::errors::Error;
    use erp_http_core::http::handler::file_asset::PendingAssetFile;
    use serde_json::json;

    use super::*;

    // 通过生产 multipart 提取器生成回款命令与文件载荷，覆盖实际 HTTP 表单合同。
    async fn extract(
        file_content: &str,
    ) -> std::result::Result<(SaveCustomerReceiptDraftRequest, Vec<PendingAssetFile>), Error> {
        let command = json!({"receipt_id": null, "expected_version": null, "receipt": {"receipt_no":"R1","counterparty_party_id":"p","received_at":1,"amount":"10.00"}, "allocations": [], "idempotency_key":"receipt-file", "attachment_asset_ids":["pending-file:invoice"]});
        let body = format!(
            "--x\r\nContent-Disposition: form-data; name=\"pending-file:invoice\"; filename=\"invoice.pdf\"\r\nContent-Type: application/pdf\r\n\r\n{file_content}\r\n--x\r\nContent-Disposition: form-data; name=\"command\"\r\n\r\n{command}\r\n--x--\r\n"
        );
        let request = Request::builder()
            .header("content-type", "multipart/form-data; boundary=x")
            .body(Body::from(body))
            .unwrap();
        let mut multipart = Multipart::from_request(request, &()).await.unwrap();
        extract_command_with_asset_files(&mut multipart).await
    }

    #[tokio::test]
    async fn receipt_draft_accepts_pdf_before_command_and_rejects_spoofed_content() {
        let (req, files) = extract("%PDF-1.7\ninvoice").await.unwrap();
        assert_eq!(req.attachment_asset_ids[0].as_ref(), "pending-file:invoice");
        assert_eq!(files.len(), 1);
        assert!(extract("not a pdf").await.is_err());
    }
}
