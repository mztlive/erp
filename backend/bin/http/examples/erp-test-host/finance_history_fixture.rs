//! Historical data shapes based on real fixture payments and effective sales revisions.

use erp_core::ids::{FileAssetId, ReceivableAccountId, SalesOrderId};
use erp_core::money::Amount;
use erp_finance::entity::payable::SupplierPaymentStatus;
use erp_finance::entity::receivable::ReceivableEntryType;
use erp_finance::repository::receivable::{ReceivableAccountRepositoryExt, ReceivableEntryRepositoryExt};
use erp_finance::repository::{PayableExt, ReceivableExt};
use erp_sales::entity::sales_order::CommercialStatus;
use erp_sales::repository::SalesOrderExt;
use erp_support::{FileAssetExt, SecurityScanStatus};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Transactional, mongo_ops};
use serde_json::{Value, json};

use super::Result;

pub(super) async fn historical_bank_receipt(
    db: Database,
    payment_id: String,
    original_image_id: String,
    pdf_id: String,
    uploader_id: String,
) -> Result<Value> {
    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                let repository = db.supplier_payments();
                let mut payment = repository
                    .find_by_id(&payment_id, executor)
                    .await?
                    .filter(|payment| {
                        payment.payment_no == "ERP-IT-HISTORICAL-PDF-PAYMENT"
                            && payment.status == SupplierPaymentStatus::Posted
                            && payment.reversed_amount == Amount::zero()
                            && payment.payment_request_id.is_some()
                            && payment.bank_receipt_asset_id.as_deref() == Some(original_image_id.as_str())
                    })
                    .ok_or("historical receipt fixture requires the exact posted integration payment")?;
                db.file_assets()
                    .find_by_id(&original_image_id, executor)
                    .await?
                    .filter(|image| image.content_type == "image/png" && image.destroyed_at.is_none())
                    .ok_or("historical receipt fixture requires the payment's original PNG")?;
                db.file_assets()
                    .find_by_id(&pdf_id, executor)
                    .await?
                    .filter(|pdf| {
                        pdf.file_name == "erp-it-historical-bank-receipt.pdf"
                            && pdf.content_type == "application/pdf"
                            && pdf.created_by == uploader_id
                            && pdf.destroyed_at.is_none()
                            && !matches!(pdf.security_scan_status, SecurityScanStatus::Rejected | SecurityScanStatus::Quarantined)
                    })
                    .ok_or("historical receipt must be the newly uploaded PDF in this lease")?;
                payment.bank_receipt_asset_id = Some(FileAssetId::new(&pdf_id));
                repository.update(&mut payment, executor).await?;
                Ok(json!({"payment_id":payment_id,"bank_receipt_asset_id":pdf_id,"version":payment.base.version}))
            })
        })
        .await
}

pub(super) async fn unaccounted_sales_revision(
    db: Database,
    sales_order_id: String,
    revision_id: String,
) -> Result<Value> {
    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                let sale = db
                    .sales_orders()
                    .find_by_id(&sales_order_id, executor)
                    .await?
                    .filter(|sale| {
                        sale.order_no == "ERP-IT-AR-UNACCOUNTED"
                            && sale.commercial_status == CommercialStatus::Effective
                            && sale.stable.current_revision_id.as_deref() == Some(revision_id.as_str())
                    })
                    .ok_or("unaccounted sales fixture requires the exact effective integration revision")?;
                let accounts = db
                    .receivable_accounts()
                    .list_by_sales_order(&SalesOrderId::new(&sales_order_id), executor)
                    .await?;
                let [account] = accounts.as_slice() else {
                    return Err("unaccounted sales fixture requires one initial receivable account".into());
                };
                let expected: Amount = "106.00".parse()?;
                if account.account_seq != 1
                    || account.source_sales_order_revision_id.as_ref() != revision_id
                    || account.customer_id != sale.customer_id
                    || account.gross_total != expected
                    || account.settled_total != Amount::zero()
                    || account.invoiced_total != Amount::zero()
                    || account.reviewed_at.is_some()
                {
                    return Err(
                        "unaccounted sales fixture cannot detach a modified or unrelated receivable".into()
                    );
                }
                let account_id = account.base.id.as_str();
                let entries = db
                    .receivable_entries()
                    .find_entries_by_accounts(&[ReceivableAccountId::new(account_id)], executor)
                    .await?;
                let [entry] = entries.as_slice() else {
                    return Err("unaccounted sales fixture requires one original receivable entry".into());
                };
                if entry.entry_type != ReceivableEntryType::Original
                    || entry.source_document_id != sales_order_id
                    || entry.source_revision_id != revision_id
                    || entry.source_sequence != 1
                    || entry.amount != expected
                {
                    return Err("unaccounted sales fixture found an unrelated original entry".into());
                }
                if db
                    .receipt_allocations()
                    .find_one(doc! {"receivable_entry_id":&entry.base.id}, executor)
                    .await?
                    .is_some()
                    || db
                        .sales_invoice_allocations()
                        .find_one(doc! {"receivable_account_id":account_id}, executor)
                        .await?
                        .is_some()
                    || db
                        .sales_invoice_requests()
                        .find_one(doc! {"receivable_account_id":account_id}, executor)
                        .await?
                        .is_some()
                {
                    return Err(
                        "unaccounted sales fixture cannot detach active receipt or invoice relations".into(),
                    );
                }
                for (collection, id, version) in [
                    (
                        <Database as ReceivableExt>::RECEIVABLE_ENTRIES,
                        entry.base.id.as_str(),
                        entry.base.version,
                    ),
                    (<Database as ReceivableExt>::RECEIVABLE_ACCOUNTS, account_id, account.base.version),
                ] {
                    let collection = db.collection::<Document>(collection);
                    let result = mongo_ops::delete_one(
                        &collection,
                        doc! {"id":id,"version":i64::try_from(version)?},
                        executor,
                    )
                    .await?;
                    if result.deleted_count != 1 {
                        return Err(
                            "initial accounting state changed before the historical fixture was staged"
                                .into(),
                        );
                    }
                }
                Ok(json!({"sales_order_id":sales_order_id,"revision_id":revision_id,
                    "customer_id":account.customer_id,"counterparty_party_id":account.counterparty_party_id,
                    "previous_account_id":account_id,"previous_entry_id":entry.base.id}))
            })
        })
        .await
}
