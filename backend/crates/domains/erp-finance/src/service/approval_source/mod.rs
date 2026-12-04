//! 审批材料的资金来源必须整单可见，且每个关联父单均可核实。
mod cash;

use erp_identity::AuthorizationService;
use erp_identity::entity::authorization::RelationKey;
use mongodb::Database;
use persistence_core::Executor;

use crate::ports::approval_source::{ApprovalSourceFacts, FundsParent};

#[derive(Clone, Copy)]
pub enum FinanceSource {
    Receipt,
    InvoiceRequest,
    Payment,
    Receivable,
    Payable,
}

/// 审批管理沿真实财务来源执行对应的整单读取检查。
pub async fn readable(
    parents: &impl ApprovalSourceFacts,
    db: &Database,
    authorization: &AuthorizationService,
    actor: &application_core::AuditActor,
    resource: FinanceSource,
    id: &str,
    executor: &mut dyn Executor,
) -> erp_query_error::Result<bool> {
    use erp_permissions::{payable, receivable};

    use crate::entity::payable::PayableSourceType;
    use crate::repository::authorization::FundsRoot;
    use crate::repository::{PayableExt, ReceivableExt};
    let permission = match resource {
        FinanceSource::Receipt => receivable::CUSTOMER_RECEIPT_DETAIL,
        FinanceSource::Payment => payable::SUPPLIER_PAYMENT_DETAIL,
        FinanceSource::InvoiceRequest => receivable::INVOICE_REQUEST_INVOICE_REQUEST_DETAIL,
        FinanceSource::Receivable => receivable::ACCOUNT_DETAIL,
        FinanceSource::Payable => payable::ACCOUNT_DETAIL,
    };
    let access = authorization.query(actor, &permission, executor).await?;
    if !FundsRoot::visible(db, id, &access, executor).await? {
        return Ok(false);
    }
    let allowed = match resource {
        FinanceSource::Receipt => cash::receipt(parents, db, id, &access, executor).await?,
        FinanceSource::Payment => cash::payment(parents, db, id, &access, executor).await?,
        FinanceSource::InvoiceRequest => {
            let Some(row) = db.sales_invoice_requests().find_by_id(id, executor).await? else {
                return Ok(false);
            };
            let sales_visible = if access.source_model(&RelationKey::parse("sales_source")?).is_ok() {
                parents
                    .visible(FundsParent::SalesOrder, row.sales_order_id.as_ref(), &access, executor)
                    .await?
            } else {
                false
            };
            if !sales_visible && parents.invoice_pending(id, actor.id(), executor).await? {
                return Err(erp_query_error::Error::Coded(
                    erp_query_error::WorkflowErrorCode::ResourceAuthorizationNotReady,
                ));
            }
            let exists = parents
                .all_exist(FundsParent::SalesOrder, &[row.sales_order_id.to_string()], executor)
                .await?;
            exists && sales_visible
        },
        FinanceSource::Receivable => {
            let Some(row) = db.receivable_accounts().find_by_id(id, executor).await? else {
                return Ok(false);
            };
            parents.visible(FundsParent::SalesOrder, row.sales_order_id.as_ref(), &access, executor).await?
        },
        FinanceSource::Payable => {
            let Some(row) = db.payable_accounts().find_by_id(id, executor).await? else {
                return Ok(false);
            };
            let Some(sources) =
                cash::payable_sources([Some((row.source_type, row.source_document_id.as_str()))])
            else {
                return Ok(false);
            };
            if !sources.exist(parents, executor).await? {
                return Ok(false);
            }
            let id = &row.source_document_id;
            match row.source_type {
                PayableSourceType::PurchaseOrder
                    if access.source_model(&RelationKey::parse("purchase_source")?).is_ok() =>
                {
                    parents.visible(FundsParent::PurchaseOrder, id, &access, executor).await?
                },
                PayableSourceType::SupplierSettlement
                    if access.source_model(&RelationKey::parse("settlement_source")?).is_ok() =>
                {
                    parents.visible(FundsParent::SupplierSettlement, id, &access, executor).await?
                },
                _ => false,
            }
        },
    };
    authorization.validate(&access, executor).await?;
    Ok(allowed)
}
