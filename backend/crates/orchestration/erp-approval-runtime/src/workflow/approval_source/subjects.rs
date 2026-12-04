//! 将冻结审批对象沿权威业务外键解析到已有根事实读取器。
mod errors;

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use erp_finance::service::approval_source::FinanceSource;
use erp_identity::entity::authorization::{AccessContext, RelatedObjects};
use erp_identity::{AccessFactsPort, Error, ResourceTargets, Result};
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::ports::{ApprovalSubjectFactsPort, ObjectKind, OrderTaskSource};
use mongodb::Database;
use persistence_core::Executor;

use super::finance_source;

/// 装配审批来源读取器，复用已经绑定的各业务资源事实端口。
pub fn approval_subject_facts(
    db: Database,
    roots: &[(String, Arc<dyn AccessFactsPort>)],
) -> Arc<dyn ApprovalSubjectFactsPort> {
    Arc::new(SubjectFacts { db, roots: roots.iter().cloned().collect() })
}

struct SubjectFacts {
    db: Database,
    roots: BTreeMap<String, Arc<dyn AccessFactsPort>>,
}

impl SubjectFacts {
    async fn source(
        &self,
        kind: DocumentType,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<(&'static str, String)> {
        if let Some(order_kind) = OrderTaskSource::approval_kind(kind) {
            return self.order_source(order_kind, id, executor).await;
        }
        match kind {
            DocumentType::StockAdjustment => Ok(("stock_adjustment", id.into())),
            DocumentType::PurchasePaymentRequest => Ok(("purchase_payment_request", id.into())),
            DocumentType::CustomerReceipt
            | DocumentType::SalesInvoiceRequest
            | DocumentType::SupplierPayment
            | DocumentType::CustomerRefund
            | DocumentType::SupplierRefund
            | DocumentType::ReceiptReversal
            | DocumentType::PaymentReversal => {
                let (source, id) = finance_source(&self.db, kind, id, executor)
                    .await?
                    .ok_or_else(errors::approval_source_incomplete)?;
                Ok((finance_resource(source), id))
            },
            _ => Err(errors::approval_source_unregistered()),
        }
    }

    async fn order_source(
        &self,
        kind: ObjectKind,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<(&'static str, String)> {
        match crate::order_source::load(&self.db, kind, id, executor)
            .await?
            .filter(|source| source.matches_kind(kind))
        {
            Some(OrderTaskSource::Sales(id)) => Ok(("sales_order", id)),
            Some(OrderTaskSource::Purchase(id)) => Ok(("purchase_order", id)),
            None => Err(errors::approval_order_source_missing()),
        }
    }
}

fn finance_resource(source: FinanceSource) -> &'static str {
    match source {
        FinanceSource::Receipt => "customer_receipt",
        FinanceSource::InvoiceRequest => "sales_invoice_request",
        FinanceSource::Payment => "supplier_payment",
        FinanceSource::Receivable => "receivable_account",
        FinanceSource::Payable => "payable_account",
    }
}

#[async_trait]
impl ApprovalSubjectFactsPort for SubjectFacts {
    async fn load(
        &self,
        context: &AccessContext,
        document_type: &str,
        business_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<RelatedObjects> {
        let kind = DocumentType::try_from_code(document_type)
            .map_err(|error| Error::ValidationError(error.to_string()))?;
        let (resource, id) = self.source(kind, business_id, executor).await?;
        let reader =
            self.roots.get(resource).ok_or_else(|| errors::approval_source_facts_missing(resource))?;
        let mut source_context = context.clone();
        source_context.resource = resource.into();
        let ids = ResourceTargets::new(&[id.as_str()])?;
        let objects = reader.load(&source_context, &ids, executor).await?;
        Ok(RelatedObjects { expected_ids: [id].into(), objects })
    }
}
