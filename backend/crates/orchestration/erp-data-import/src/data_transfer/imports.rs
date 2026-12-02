use application_core::AuditActor;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use erp_core::common::time::Instant;
use erp_supplier_catalog::supply_governance::offering::batch::{BatchRequest, Targeted};
use erp_supply::dto::supplier_offering::{
    ReviseSupplierOfferingRequest, UpdateSupplierOfferingAvailabilityRequest,
};
use persistence_core::{Executor, Transactional};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{BusinessTransfers, TransferKind, TransferResult};
use crate::sales_inquiry_import::SalesInquiryImportProcess;
use crate::{Error, Result};

pub(super) fn decode<T: DeserializeOwned>(input: &Value) -> Result<T> {
    serde_json::from_value(input.clone())
        .map_err(|_| crate::errors::messages::data_transfer::file_handle_missing())
}
pub(super) fn required<'a>(input: &'a Value, key: &str) -> Result<&'a str> {
    input[key].as_str().filter(|s| !s.trim().is_empty()).ok_or_else(|| {
        let field = match key {
            "file_name" => "文件名",
            "content_base64" => "上传文件",
            "customer_id" => "客户",
            "inquiry_id" => "询价单",
            "task_id" => "采购任务",
            "preview_id" => "导入预览",
            _ => "必要资料",
        };
        Error::ValidationError(crate::errors::formatting::data_transfer!(required_invalid, field = field))
    })
}
pub(super) fn version(input: &Value) -> Result<u64> {
    input["expected_version"].as_u64().ok_or_else(crate::errors::messages::data_transfer::revision_missing)
}
impl BusinessTransfers {
    pub(super) async fn prepare_import(
        &self,
        kind: TransferKind,
        input: Value,
        actor: &AuditActor,
    ) -> Result<Value> {
        self.authorize_import(kind, &input, &Value::Null, actor).await?;
        if matches!(kind, TransferKind::InquiryPreview | TransferKind::InquiryCreationPreview) {
            let file = required(&input, "file_name")?;
            let bytes = STANDARD
                .decode(required(&input, "content_base64")?)
                .map_err(|_| crate::errors::messages::data_transfer::read_file_unreadable())?;
            if bytes.is_empty()
                || bytes.len() > 5 * 1024 * 1024
                || !file.to_ascii_lowercase().ends_with(".xlsx")
            {
                return Err(crate::errors::messages::data_transfer::xlsx_selection_exceeded());
            }
        }
        Ok(input)
    }
    pub(super) async fn authorize_import(
        &self,
        kind: TransferKind,
        input: &Value,
        authorization: &Value,
        actor: &AuditActor,
    ) -> Result<()> {
        if authorization["expires_at"].as_i64().is_some_and(|at| at <= Instant::now().unix_secs()) {
            return Err(crate::errors::messages::data_transfer::import_expired());
        }
        match kind {
            TransferKind::InquiryPreview | TransferKind::InquiryCreationPreview => {
                let service = self.services.inquiry.clone();
                let actor = actor.clone();
                let input = input.clone();
                self.db
                    .client()
                    .with_transaction(move |executor| {
                        Box::pin(
                            async move { authorize_inquiry(&service, kind, &input, &actor, executor).await },
                        )
                    })
                    .await?;
            },
            TransferKind::SupplyBatch => {
                self.supply_batch(input, actor, true).await?;
            },
            TransferKind::PortalBatch => return self.portal_authorize(input, actor).await,
            TransferKind::SupplierQuotePreview => {
                self.quote_context(input, actor).await?;
            },
            _ => return Err(crate::errors::messages::data_transfer::import_task_unsupported()),
        }
        Ok(())
    }
    pub(super) async fn import(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
    ) -> Result<TransferResult> {
        let service = self.services.inquiry.clone();
        let result = match kind {
            TransferKind::InquiryPreview | TransferKind::InquiryCreationPreview => {
                let bytes = STANDARD
                    .decode(required(input, "content_base64")?)
                    .map_err(|_| crate::errors::messages::data_transfer::read_file_unreadable())?;
                let file = required(input, "file_name")?;
                let preview = if kind == TransferKind::InquiryPreview {
                    service
                        .preview(actor, required(input, "inquiry_id")?, version(input)?, file, bytes)
                        .await?
                } else {
                    service.preview_creation(actor, required(input, "customer_id")?, file, bytes).await?
                };
                serde_json::to_value(preview).map_err(json_error)?
            },
            TransferKind::SupplyBatch => self.supply_batch(input, actor, false).await?,
            TransferKind::PortalBatch => self.portal_batch(input, actor).await?,
            TransferKind::SupplierQuotePreview => self.quote_preview(input, actor).await?,
            _ => return Err(crate::errors::messages::data_transfer::import_task_unsupported()),
        };

        let authorization = json!({"expires_at":result.get("expires_at")});
        TransferResult::file(
            "处理结果.json".into(),
            "application/json",
            serde_json::to_vec(&result).map_err(json_error)?,
            authorization,
        )
    }
    pub(super) async fn supply_batch(
        &self,
        input: &Value,
        actor: &AuditActor,
        validate: bool,
    ) -> Result<Value> {
        let service = self.services.offerings.clone();
        let mut request = input.clone();
        request["validate_only"] = json!(validate);
        let result = match required(input, "mode")? {
            "revise" => {
                service
                    .batch(decode::<BatchRequest<Targeted<ReviseSupplierOfferingRequest>>>(&request)?, actor)
                    .await?
            },
            "availability" => {
                service
                    .batch(
                        decode::<BatchRequest<Targeted<UpdateSupplierOfferingAvailabilityRequest>>>(
                            &request,
                        )?,
                        actor,
                    )
                    .await?
            },
            _ => {
                return Err(crate::errors::messages::data_transfer::update_product_unsupported());
            },
        };
        serde_json::to_value(result).map_err(json_error)
    }
}

// 使用提交或读取用例的原快照检查询价目标及其业务版本。
//
// service、kind、input 为固定询价任务和原始业务参数，actor、executor 为本次身份与原执行器。
//
// 当前目标或创建归属以及业务版本满足时成功。
//
// 非询价任务、无权限、对象缺失或业务版本变化时拒绝。
pub(super) async fn authorize_inquiry(
    service: &SalesInquiryImportProcess,
    kind: TransferKind,
    input: &Value,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    match kind {
        TransferKind::InquiryPreview => service
            .require_import(actor, required(input, "inquiry_id")?, executor)
            .await?
            .ensure_version(version(input)?)?,
        TransferKind::InquiryCreationPreview => {
            service.creation_header(actor, required(input, "customer_id")?, executor).await?;
        },
        _ => return Err(crate::errors::messages::data_transfer::task_inquiry_invalid()),
    }
    Ok(())
}

fn json_error(_: serde_json::Error) -> Error {
    crate::errors::messages::data_transfer::task_result_unavailable()
}
