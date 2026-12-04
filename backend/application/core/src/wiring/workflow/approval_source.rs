//! 审批管理沿真实业务来源授权；任务参与者不调用普通业务范围。

mod cash;

use std::sync::Arc;

use application_core::AuditActor;
use erp_core::ids::{CustomerRefundId, PaymentReversalId, ReceiptReversalId, SupplierRefundId};
use erp_finance::repository::{PayableExt, ReceivableExt};
use erp_identity::AuthorizationService;
use erp_identity::entity::authorization::RelationKey;
use erp_returns::repository::ReturnsExt;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::ports::OrderTaskSource;
use mongodb::Database;
use persistence_core::Executor;

use super::order_access;
use crate::wiring::authorization::resource_grants::invoice_pending;
use crate::wiring::errors::{Error, Result};
use crate::wiring::inventory::inventory_service;

#[derive(Clone, Copy)]
enum FinanceSource {
    Receipt,
    InvoiceRequest,
    Payment,
    Receivable,
    Payable,
}

// 管理访问必须覆盖完整来源对象；缺失来源和未接入类型一律拒绝。
// `authorization` 为启动时完整绑定的共享授权服务，`executor` 为调用方执行器。
// 来源详情可读时返回 `true`；类型未接入、来源缺失或无权限时返回 `false`。
// 订单来源、库存或资金来源查询中的非拒绝类错误原样返回。
pub(super) async fn readable(
    db: &Database,
    authorization: &Arc<AuthorizationService>,
    actor: &AuditActor,
    kind: DocumentType,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    if OrderTaskSource::approval_kind(kind).is_some() {
        return Ok(order_access::approval_readable(db, authorization, actor, kind, id, executor).await?);
    }
    if kind == DocumentType::StockAdjustment {
        return stock_readable(db, authorization, actor, id, executor).await;
    }
    let Some((resource, source_id)) = finance_source(db, kind, id, executor).await? else {
        return Ok(false);
    };
    match finance_source_readable(db, authorization, actor, resource, &source_id, executor)
        .await
        .map_err(Error::from)
    {
        Err(Error::Forbidden(_) | Error::NotFound(_)) => Ok(false),
        result => result,
    }
}

// 审批管理员查看库存调整资料时，沿真实调整单的仓库范围决定读取资格。
async fn stock_readable(
    db: &Database,
    authorization: &Arc<AuthorizationService>,
    actor: &AuditActor,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    match inventory_service(db.clone(), authorization.clone())
        .readable_stock_adjustment(id, actor, executor)
        .await
        .map_err(Error::from)
    {
        Ok(_) => Ok(true),
        Err(Error::Forbidden(_) | Error::NotFound(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

// 校验审批材料权限时按强外键获取真实财务来源，结算主体身份不能替代来源数据授权。
async fn finance_source(
    db: &Database,
    kind: DocumentType,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<(FinanceSource, String)>> {
    match kind {
        DocumentType::CustomerReceipt => Ok(Some((FinanceSource::Receipt, id.into()))),
        DocumentType::SalesInvoiceRequest => Ok(Some((FinanceSource::InvoiceRequest, id.into()))),
        DocumentType::SupplierPayment => Ok(Some((FinanceSource::Payment, id.into()))),
        DocumentType::CustomerRefund => customer_refund_source(db, id, executor).await,
        DocumentType::SupplierRefund => supplier_refund_source(db, id, executor).await,
        DocumentType::ReceiptReversal => Ok(db
            .receipt_reversals()
            .find_by_id(&ReceiptReversalId::new(id), executor)
            .await?
            .map(|row| (FinanceSource::Receipt, row.original_customer_receipt_id.to_string()))),
        DocumentType::PaymentReversal => Ok(db
            .payment_reversals()
            .find_by_id(&PaymentReversalId::new(id), executor)
            .await?
            .map(|row| (FinanceSource::Payment, row.original_supplier_payment_id.to_string()))),
        _ => Ok(None),
    }
}

// 为客户退款审批查找可授权来源时，只使用关联原回款或应收分录的真实子账。
async fn customer_refund_source(
    db: &Database,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<(FinanceSource, String)>> {
    let Some(row) = db.customer_refunds().find_by_id(&CustomerRefundId::new(id), executor).await? else {
        return Ok(None);
    };
    match (row.original_receipt_id, row.original_receivable_entry_id) {
        (Some(id), None) => Ok(Some((FinanceSource::Receipt, id.to_string()))),
        (None, Some(id)) => Ok(db
            .receivable_entries()
            .find_by_id(&id, executor)
            .await?
            .map(|entry| (FinanceSource::Receivable, entry.receivable_account_id.to_string()))),
        _ => Ok(None),
    }
}

// 为供应商退款审批沿原付款或应付分录确定访问范围，由资金读取器识别采购或结算来源。
async fn supplier_refund_source(
    db: &Database,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<(FinanceSource, String)>> {
    let Some(row) = db.supplier_refunds().find_by_id(&SupplierRefundId::new(id), executor).await? else {
        return Ok(None);
    };
    match (row.original_payment_id, row.original_payable_entry_id) {
        (Some(id), None) => Ok(Some((FinanceSource::Payment, id.to_string()))),
        (None, Some(id)) => Ok(db
            .payable_entries()
            .find_by_id(&id, executor)
            .await?
            .map(|entry| (FinanceSource::Payable, entry.payable_account_id.to_string()))),
        _ => Ok(None),
    }
}

/// 审批管理沿真实财务来源执行对应的整单读取检查。
async fn finance_source_readable(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &application_core::AuditActor,
    resource: FinanceSource,
    id: &str,
    executor: &mut dyn Executor,
) -> erp_query_error::Result<bool> {
    use erp_finance::entity::payable::PayableSourceType;
    use erp_finance::repository::authorization::FundsRoot;
    use erp_finance::repository::{PayableExt, ReceivableExt};
    use erp_permissions::{payable, receivable};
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
        FinanceSource::Receipt => cash::receipt(db, id, &access, executor).await?,
        FinanceSource::Payment => cash::payment(db, id, &access, executor).await?,
        FinanceSource::InvoiceRequest => {
            let Some(row) = db.sales_invoice_requests().find_by_id(id, executor).await? else {
                return Ok(false);
            };
            let sales_visible = if access.source_model(&RelationKey::parse("sales_source")?).is_ok() {
                !erp_sales::repository::sales_order::funds_scope::versions(
                    db,
                    &access,
                    &[row.sales_order_id.to_string()],
                    executor,
                )
                .await?
                .is_empty()
            } else {
                false
            };
            if !sales_visible && invoice_pending(db, id, actor.id(), executor).await? {
                return Err(erp_query_error::Error::Coded(
                    erp_query_error::WorkflowErrorCode::ResourceAuthorizationNotReady,
                ));
            }
            let orders = db.sales_orders().find_orders_by_ids(&[row.sales_order_id], executor).await?;
            !orders.is_empty() && sales_visible
        },
        FinanceSource::Receivable => {
            let Some(row) = db.receivable_accounts().find_by_id(id, executor).await? else {
                return Ok(false);
            };
            !erp_sales::repository::sales_order::funds_scope::versions(
                db,
                &access,
                &[row.sales_order_id.to_string()],
                executor,
            )
            .await?
            .is_empty()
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
            if !sources.exist(db, executor).await? {
                return Ok(false);
            }
            let source = [row.source_document_id];
            match row.source_type {
                PayableSourceType::PurchaseOrder
                    if access.source_model(&RelationKey::parse("purchase_source")?).is_ok() =>
                {
                    !erp_procurement::repository::purchase_order::funds_scope::versions(
                        db, &access, &source, executor,
                    )
                    .await?
                    .is_empty()
                },
                PayableSourceType::SupplierSettlement
                    if access.source_model(&RelationKey::parse("settlement_source")?).is_ok() =>
                {
                    !erp_supply::repository::supplier_settlement::funds_scope::versions(
                        db, &access, &source, executor,
                    )
                    .await?
                    .is_empty()
                },
                _ => false,
            }
        },
    };
    authorization.validate(&access, executor).await?;
    Ok(allowed)
}
