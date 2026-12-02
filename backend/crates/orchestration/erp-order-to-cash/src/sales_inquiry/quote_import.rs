//! 回填报价按任务原子导入；文件身份不授予权限，事务内重新核验需求及供应关系。
use std::collections::BTreeSet;

use application_core::AuditActor;
use erp_permissions::supplier;
use erp_sales::entity::sales_inquiry::SalesInquiry;
use erp_supply::inquiry::InquirySupplyService;
use erp_workflow::entity::work_item::WorkItem;
use persistence_core::Executor;
use serde::{Deserialize, Serialize};

use super::SalesInquiryProcess;
use super::dto::InquiryMutationView;
use super::execution::InquiryCommand;
use super::internal_quote::{InquiryQuoteInput, ResolvedInquiryQuote};
use crate::{Error, Result};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportedInquiryQuote {
    pub source: String,
    pub sku_id: String,
    pub quote: InquiryQuoteInput,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportInquiryQuotesCommand {
    pub command_key: String,
    pub expected_version: u64,
    pub task_id: String,
    pub task_version: u64,
    pub requirement_version: u32,
    pub feedback_round: u32,
    pub rows: Vec<ImportedInquiryQuote>,
}

impl ImportInquiryQuotesCommand {
    fn validate(&self) -> Result<()> {
        if self.rows.is_empty() || self.rows.len() > 1000 {
            return Err(crate::errors::messages::sales_inquiry::import_supplier_invalid());
        }

        let mut seen = BTreeSet::new();
        for row in &self.rows {
            if row.source.trim().is_empty() || row.source.chars().count() > 256 {
                return Err(crate::errors::messages::sales_inquiry::import_source_missing());
            }
            if !seen.insert((row.quote.line_id.as_str(), row.quote.supplier_id.as_ref())) {
                return Err(Error::ValidationError(crate::errors::formatting::sales_inquiry!(
                    supplier_product_duplicate,
                    row.source
                )));
            }
            if !row.quote.terms.unavailable && row.quote.terms.freight_gross.is_none() {
                return Err(Error::ValidationError(crate::errors::formatting::sales_inquiry!(
                    freight_invalid,
                    row.source
                )));
            }
        }
        Ok(())
    }
}

impl SalesInquiryProcess {
    /// 原子保存多份回填报价，复用采购任务权限和原命令恢复。
    ///
    /// `actor` 为采购，`id` 为询价，`request` 为预览后确认的数据。返回安全命令回执，不向销售公开内部成本。
    ///
    /// 任一报价、版本或权限失效时拒绝整批，不保存部分成功数据。
    pub async fn import_internal_quotes(
        &self,
        actor: &AuditActor,
        id: &str,
        request: ImportInquiryQuotesCommand,
    ) -> Result<InquiryMutationView> {
        request.validate()?;
        self.execute(actor, id, InquiryCommand::ImportQuotes(Box::new(request))).await
    }

    pub(super) async fn append_imported_quotes(
        &self,
        actor: &AuditActor,
        inquiry: &SalesInquiry,
        task: &WorkItem,
        request: &ImportInquiryQuotesCommand,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        inquiry.ensure_processing(request.expected_version)?;
        if request.requirement_version != inquiry.requirement_version
            || inquiry.feedback_round.checked_add(1) != Some(request.feedback_round)
        {
            return Err(
                crate::errors::messages::sales_inquiry::request_requirement_version_inquiry_conflict(),
            );
        }

        let prior = InquirySupplyService::new(self.db.clone())
            .quotes(&inquiry.base.id, inquiry.requirement_version, executor)
            .await?;

        for row in &request.rows {
            let line = inquiry.responsibility_line(task.responsibility_scope_ids(), &row.quote.line_id)?;
            if line.sku_id != row.sku_id {
                return Err(Error::ValidationError(crate::errors::formatting::sales_inquiry!(
                    product_inquiry_mismatch,
                    row.source
                )));
            }
            let quote =
                ResolvedInquiryQuote::new(&row.quote, line).map_err(|error| row_error(&row.source, error))?;
            if quote.matches_prior_reply(&prior, inquiry, request.feedback_round) {
                continue;
            }

            self.services
                .suppliers
                .require_with(actor, &supplier::DETAIL, row.quote.supplier_id.as_ref(), executor)
                .await
                .map_err(|error| row_error(&row.source, error.into()))?;
            self.append_resolved_quote(actor, inquiry, quote, executor)
                .await
                .map_err(|error| row_error(&row.source, error))?;
        }
        Ok(())
    }
}

fn row_error(source: &str, error: Error) -> Error {
    match error {
        Error::ValidationError(message) => Error::ValidationError(crate::errors::formatting::sales_inquiry!(
            source_message_invalid,
            source = source,
            message = message
        )),
        Error::BusinessLogicError(message) => Error::BusinessLogicError(
            crate::errors::formatting::sales_inquiry!(source_message, source = source, message = message),
        ),
        Error::ConflictError(message) => Error::ConflictError(crate::errors::formatting::sales_inquiry!(
            row_error_source_message,
            source = source,
            message = message
        )),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use std::mem::discriminant;

    use serde_json::json;

    use super::*;

    fn request() -> ImportInquiryQuotesCommand {
        serde_json::from_value(json!({
            "command_key":"import", "expected_version":1, "task_id":"task", "task_version":1,
            "requirement_version":1, "feedback_round":1,
            "rows":[{"source":"甲报价表.xlsx 第5行", "sku_id":"sku", "quote":{
                "quote_id":null,"revision_no":1,"line_id":"line","supplier_id":"supplier",
                "supplier_offering_id":"offering", "internal_note":"",
                "terms":{"unit_cost_gross":"10","input_tax_rate":"0.13","available_quantity":"10",
                    "expected_delivery_date":"2026-10-25","valid_to":null,"freight_gross":"0"}
            }}]
        }))
        .unwrap()
    }

    #[test]
    fn batch_accepts_complete_rows_and_rejects_duplicates_missing_freight_and_empty_batch() {
        let mut input = request();
        input.validate().unwrap();

        input.rows.push(input.rows[0].clone());
        assert!(input.validate().is_err());

        input.rows.pop();
        input.rows[0].quote.terms.freight_gross = None;
        assert!(input.validate().is_err());

        input.rows.clear();
        assert!(input.validate().is_err());
    }

    #[test]
    fn row_context_preserves_error_classes_and_only_prefixes_existing_business_errors() {
        for error in [
            Error::ValidationError("原错误".into()),
            Error::BusinessLogicError("原错误".into()),
            Error::ConflictError("原错误".into()),
        ] {
            let expected = discriminant(&error);
            let error = row_error("报价表第5行", error);
            assert_eq!(discriminant(&error), expected);
            assert!(matches!(
                error,
                Error::ValidationError(message)
                    | Error::BusinessLogicError(message)
                    | Error::ConflictError(message)
                    if message == "报价表第5行：原错误"
            ));
        }

        assert!(matches!(
            row_error("报价表第5行", Error::Forbidden("不可见".into())),
            Error::Forbidden(message) if message == "不可见"
        ));
        assert!(matches!(
            row_error("报价表第5行", Error::Internal("存储失败".into())),
            Error::Internal(message) if message == "存储失败"
        ));
    }
}
