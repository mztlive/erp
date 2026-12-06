//! Restore narrowly scoped historical master-data states in an isolated test lease.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_party::{PartyExt, SensitiveFieldKind};
use erp_support::{BulkJobExt, FileAssetExt, LEGACY_IMPORT_DOMAIN_JOB_TYPE};
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChangeRequest {
    operation: Operation,
    record_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    SoftDeleteFileAsset,
    SoftDeletePartyAddress,
    ClearPartyCurrentRevision,
    AdvanceOpenImportWorkItemRevision,
    BeginLegacyImport,
    BeginLegacyImportWithPendingJob,
    BackdateMixedQualitySale,
    SetMixedVoucherOpeningPending,
    ReadMixedVoucherHistory,
    SoftDeleteCompany,
    AdvanceSupplierPartyRevision,
    IssueExpiredSupplierMobileToken,
}

pub(super) async fn change(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(command): Json<ChangeRequest>,
) -> Response {
    let db_name = match state.fixture_db_name(&headers, &lease_id) {
        Ok(db_name) => db_name,
        Err(response) => return response,
    };
    let db = state.client.database(&db_name);
    let result = if matches!(command.operation, Operation::IssueExpiredSupplierMobileToken) {
        let application = {
            let leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
            leases.get(&lease_id).map(|lease| lease.app.worker_state().application().clone())
        };
        match application {
            Some(app) => {
                issue_expired_supplier_mobile_token(&db, &command.record_id, app.sensitive_data().as_ref())
                    .await
            },
            None => Err("unknown lease".into()),
        }
    } else {
        apply(db, command).await
    };
    match result {
        Ok(data) => json_response(StatusCode::OK, json!({"ok": true, "data": data})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn apply(db: Database, command: ChangeRequest) -> Result<Value> {
    let mut filter = doc! { "id": &command.record_id, "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
    let (collection, update) = match command.operation {
        Operation::SoftDeleteFileAsset => {
            filter.insert("file_name", "legacy-deleted-whitelist.pdf");
            filter.insert("version", 1);
            (Database::FILE_ASSETS, doc! { "deleted_at": now()? })
        },
        Operation::SoftDeletePartyAddress => {
            filter.insert("contact_name", "IT-HISTORY-DELETED-ADDRESS");
            filter.insert("is_default", false);
            filter.insert("status", "active");
            filter.insert("version", 1);
            (Database::PARTY_ADDRESSES, doc! { "deleted_at": now()? })
        },
        Operation::ClearPartyCurrentRevision => {
            filter.insert("party_no", "IT-HISTORY-MISSING-REVISION");
            filter.insert("status", "active");
            filter.insert("version", 1);
            filter.insert("current_revision_id", doc! { "$ne": Bson::Null });
            (Database::PARTIES, doc! { "current_revision_id": Bson::Null })
        },
        Operation::AdvanceOpenImportWorkItemRevision => {
            filter.insert("work_item_type", "IMPORT_BUSINESS_CONFIRMATION");
            filter.insert("business_object_type", "LEGACY_IMPORT_BATCH");
            filter.insert("status", "OPEN");
            filter.insert("version", 1);
            ("work_items", doc! { "last_activity_at": now()? })
        },
        Operation::BeginLegacyImport | Operation::BeginLegacyImportWithPendingJob => {
            begin_legacy_import(
                db,
                &command.record_id,
                matches!(command.operation, Operation::BeginLegacyImport),
            )
            .await?;
            return Ok(Value::Null);
        },
        Operation::BackdateMixedQualitySale => {
            backdate_mixed_quality_sale(&db, &command.record_id).await?;
            return Ok(Value::Null);
        },
        Operation::SetMixedVoucherOpeningPending | Operation::ReadMixedVoucherHistory => {
            return mixed_voucher_history(
                &db,
                &command.record_id,
                matches!(command.operation, Operation::SetMixedVoucherOpeningPending),
            )
            .await;
        },
        Operation::SoftDeleteCompany => {
            filter.insert("party_no", "IT-HISTORY-COMPANY-REMOVED");
            filter.insert("company_profile", doc! {"$type": "object"});
            filter.insert("version", 1);
            (Database::PARTIES, doc! { "deleted_at": now()? })
        },
        Operation::AdvanceSupplierPartyRevision => {
            historical_supplier(&db, doc! {"party_id": &command.record_id, "version": 1}).await?;
            filter.insert("party_no", "IT-HISTORY-SUPPLIER-PARTY");
            filter.insert("version", 1);
            (Database::PARTIES, doc! {"updated_at": now()?})
        },
        Operation::IssueExpiredSupplierMobileToken => unreachable!(),
    };
    let write = db
        .collection::<Document>(collection)
        .update_one(filter, doc! { "$set": update, "$inc": { "version": 1 } })
        .await?;
    verify(write.modified_count)?;
    Ok(Value::Null)
}

const QUALITY_PHYSICAL: &str = "IT-MIXED-QUALITY-PHYSICAL";
const QUALITY_VOUCHER: &str = "IT-MIXED-QUALITY-VOUCHER";
const QUALITY_OTHER: &str = "IT-MIXED-QUALITY-OTHER";

async fn backdate_mixed_quality_sale(db: &Database, id: &str) -> Result<()> {
    let mut session = db.client().start_session().await?;
    session.start_transaction().await?;
    let orders = db.collection::<Document>("sales_orders");
    let revisions = db.collection::<Document>("sales_order_revisions");
    let filter = doc! {
        "id": id, "order_no": {"$in": [QUALITY_PHYSICAL, QUALITY_VOUCHER, QUALITY_OTHER]},
        "commercial_status": "EFFECTIVE", "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        "attribution.attributed_at": {"$type": ["int", "long"]},
    };
    let order = orders
        .find_one(filter.clone())
        .session(&mut session)
        .await?
        .ok_or("fixture requires an existing effective mixed-quality sale in this lease")?;
    let effective: i64 = match (order.get_str("order_no")?, order.get_str("business_type")?) {
        (QUALITY_PHYSICAL, "GOODS_SERVICE") => 1_794_283_200,
        (QUALITY_VOUCHER, "VOUCHER") => 1_794_715_200,
        (QUALITY_OTHER, "GOODS_SERVICE") => 1_794_974_400,
        _ => return Err("mixed-quality order type does not match its fixture case".into()),
    };
    let current = order.get("effective_at").ok_or("effective sale omitted its time")?;
    let attributed = order
        .get_document("attribution")?
        .get("attributed_at")
        .ok_or("effective sale omitted frozen attribution time")?;
    if current != attributed {
        return Err("fixture requires sale and attribution timestamps to agree".into());
    }
    let version = order.get("version").ok_or("effective sale omitted its version")?;
    let written_revision = revisions
        .update_one(
            doc! {
                "id": order.get_str("current_revision_id")?, "sales_order_id": id, "effective_at": current,
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            },
            doc! { "$set": {"effective_at": effective} },
        )
        .session(&mut session)
        .await?;
    verify(written_revision.modified_count)?;
    let mut guard = filter;
    guard.insert("version", version.clone());
    let written_order = orders.update_one(
        guard,
        doc! {"$set": {"effective_at": effective, "attribution.attributed_at": effective}, "$inc": {"version": 1}},
    ).session(&mut session).await?;
    verify(written_order.modified_count)?;
    session.commit_transaction().await?;
    Ok(())
}

async fn mixed_voucher_history(db: &Database, id: &str, update: bool) -> Result<Value> {
    let mut session = db.client().start_session().await?;
    session.start_transaction().await?;
    let accounts = db.collection::<Document>("receivable_accounts");
    let account_filter = doc! {"id": id, "account_seq": 1, "deleted_at": NOT_DELETED_TIMESTAMP_BSON};
    let account = accounts
        .find_one(account_filter.clone())
        .session(&mut session)
        .await?
        .ok_or("fixture requires an existing initial receivable in this lease")?;
    let sale_id = account.get_str("sales_order_id")?;
    db.collection::<Document>("sales_orders").find_one(doc! {
        "id": sale_id, "order_no": QUALITY_VOUCHER, "business_type": "VOUCHER", "commercial_status": "EFFECTIVE",
        "customer_id": account.get_str("customer_id")?, "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
    }).session(&mut session).await?.ok_or("initial receivable does not belong to the mixed-quality voucher fixture")?;
    let expected_status = if update {
        let mut guard = account_filter;
        guard.insert("review_status", "not_applicable");
        let result = accounts
            .update_one(
                guard,
                doc! {
                    "$set": {"review_status": "opening_pending"}, "$inc": {"version": 1},
                },
            )
            .session(&mut session)
            .await?;
        verify(result.modified_count)?;
        "opening_pending"
    } else {
        account.get_str("review_status")?
    };
    let count = db
        .collection::<Document>("work_items")
        .count_documents(doc! {
            "work_item_type": {"$in": ["CARD_FUNDS_REVIEW", "CARD_FUNDS_DELTA_REVIEW"]},
            "business_object_type": "receivable_account", "business_object_id": id,
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        })
        .session(&mut session)
        .await?;
    session.commit_transaction().await?;
    Ok(json!({"review_status": expected_status, "review_task_count": count}))
}

async fn historical_supplier(db: &Database, mut filter: Document) -> Result<Document> {
    filter.insert("supplier_no", "IT-HISTORY-SUPPLIER");
    filter.insert("deleted_at", NOT_DELETED_TIMESTAMP_BSON);
    db.collection::<Document>("supplier_accounts")
        .find_one(filter)
        .await?
        .ok_or_else(|| "fixture requires the isolated historical supplier in this lease".into())
}

async fn issue_expired_supplier_mobile_token(
    db: &Database,
    supplier_id: &str,
    codec: &erp_party::SensitiveDataCodec,
) -> Result<Value> {
    let supplier = historical_supplier(db, doc! {"id": supplier_id}).await?;
    let contact = db
        .collection::<Document>("party_contacts")
        .find_one(doc! {
            "party_id": supplier.get_str("party_id")?, "contact_name": "集成历史供应商联系人",
            "is_default": true, "status": "active", "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        })
        .await?
        .ok_or("fixture requires the supplier's existing default contact")?;
    let expires_at = u64::try_from(now()? - 60)?;
    let token = codec.issue_reveal_token(
        SensitiveFieldKind::ContactMobile,
        contact.get_str("id")?,
        supplier_id,
        expires_at,
    )?;
    Ok(json!({"reveal_token": token, "expires_at": expires_at}))
}

async fn begin_legacy_import(db: Database, id: &str, start_job: bool) -> Result<()> {
    let now = now()?;
    let mut session = db.client().start_session().await?;
    session.start_transaction().await?;
    let batches = db.collection::<Document>("legacy_import_batches");
    let jobs = db.collection::<Document>(Database::BACKGROUND_JOBS);
    let batch_filter = doc! {
        "id": id, "batch_no": "IT-IMP-legacy-history-integration", "source_object_set": "CUSTOMER",
        "status": "ready_to_apply", "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        "success_rows": 0, "failed_rows": 0,
    };
    let batch = batches
        .find_one(batch_filter.clone())
        .session(&mut session)
        .await?
        .ok_or("fixture requires a confirmed CUSTOMER batch without applied rows in this lease")?;
    let job_filter = doc! {
        "job_type": "import", "domain_job_type": LEGACY_IMPORT_DOMAIN_JOB_TYPE, "domain_job_id": id,
        "request_id": batch.get_str("batch_no")?, "total_count": batch.get("total_rows").ok_or("batch omitted row count")?,
        "status": "pending", "processed_count": 0, "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
    };
    if start_job {
        let job_write = jobs.update_one(job_filter, doc! {
            "$set": {"status": "running", "started_at": now, "last_progress_at": now, "updated_at": now},
            "$inc": {"version": 1},
        }).session(&mut session).await?;
        verify(job_write.modified_count)?;
    } else {
        jobs.find_one(job_filter)
            .session(&mut session)
            .await?
            .ok_or("fixture requires a real pending background job for this confirmed batch")?;
    }
    let batch_write = batches
        .update_one(
            batch_filter,
            doc! {
                "$set": {"status": "importing", "updated_at": now}, "$inc": {"version": 1},
            },
        )
        .session(&mut session)
        .await?;
    verify(batch_write.modified_count)?;
    session.commit_transaction().await?;
    Ok(())
}

fn now() -> Result<i64> {
    Ok(i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?)
}

fn verify(modified: u64) -> Result<()> {
    if modified != 1 {
        return Err("fixture expected exactly one matching record state update in this lease".into());
    }
    Ok(())
}
