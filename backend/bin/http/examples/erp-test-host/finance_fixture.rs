//! Prepare isolated finance fixtures for the production API tests.

#[path = "finance_history_fixture.rs"]
mod history;

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_core::common::time::{BusinessDate, Instant};
use erp_core::field_update::FieldUpdate;
use erp_core::ids::PartyBankAccountId;
use erp_core::money::Amount;
use erp_finance::entity::supplier_deposit::{
    DepositAccountIdentity, DepositCurrency, FundsEvidencePage, FundsScanWindow,
};
use erp_finance::repository::SupplierDepositExt;
use erp_finance::service::supplier_deposit::SupplierDepositService;
use erp_party::repository::PartyBankAccountRepositoryExt;
use erp_party::{
    EffectiveRecordStatus, PartyBankAccount, PartyBankAccountData, PartyBankAccountUpdate, PartyExt,
    PartyStatus, SensitiveDataCodec,
};
use erp_supplier::{SupplierAccountStatus, SupplierExt};
use erp_supply::api_order::{ApiOrderExt, ApiOrderStage};
use erp_supply::repository::SupplierFulfillmentExt;
use mongodb::Database;
use mongodb::bson::{Bson, doc};
use persistence_core::Transactional;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WriteTarget {
    PurchaseOrders,
    PayableEntries,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum FinanceScenario {
    WriteFault {
        target: WriteTarget,
        enabled: bool,
    },
    PrepareSupplierBanks {
        supplier_id: String,
    },
    SwitchSupplierDefault {
        supplier_id: String,
        old_default_id: String,
        new_default_id: String,
    },
    VerifiedNoCharge {
        account_id: String,
        reservation_id: String,
    },
    HistoricalBankReceipt {
        payment_id: String,
        original_image_id: String,
        pdf_id: String,
        uploader_id: String,
    },
    UnaccountedSalesRevision {
        sales_order_id: String,
        revision_id: String,
    },
}

pub(super) async fn scenario(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(command): Json<FinanceScenario>,
) -> Response {
    let db_name = match state.fixture_db_name(&headers, &lease_id) {
        Ok(db_name) => db_name,
        Err(response) => return response,
    };
    let codec = {
        let leases = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
        leases.get(&lease_id).map(|lease| lease.app.worker_state().application().sensitive_data())
    };
    let Some(codec) = codec else {
        return json_response(StatusCode::NOT_FOUND, json!({"ok":false,"error":"lease ended"}));
    };
    let db = state.client.database(&db_name);
    let result = match command {
        FinanceScenario::WriteFault { target, enabled } => write_fault(&db, target, enabled).await,
        FinanceScenario::PrepareSupplierBanks { supplier_id } => prepare_banks(db, supplier_id, codec).await,
        FinanceScenario::SwitchSupplierDefault { supplier_id, old_default_id, new_default_id } => {
            switch_default(db, supplier_id, old_default_id, new_default_id).await
        },
        FinanceScenario::VerifiedNoCharge { account_id, reservation_id } => {
            verified_no_charge(db, account_id, reservation_id).await
        },
        FinanceScenario::HistoricalBankReceipt { payment_id, original_image_id, pdf_id, uploader_id } => {
            history::historical_bank_receipt(db, payment_id, original_image_id, pdf_id, uploader_id).await
        },
        FinanceScenario::UnaccountedSalesRevision { sales_order_id, revision_id } => {
            history::unaccounted_sales_revision(db, sales_order_id, revision_id).await
        },
    };
    match result {
        Ok(value) => json_response(StatusCode::OK, json!({"ok":true,"data":value})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn verified_no_charge(db: Database, account_id: String, reservation_id: String) -> Result<Value> {
    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                let account = db.supplier_deposit_accounts().find_by_id(&account_id, executor).await?
                    .filter(|account| account.identity.external_account_ref == "erp-it-existing-deposit-account")
                    .ok_or("no-charge fixture requires its lease-local test account")?;
                let reservation = db.supplier_deposit_reservations().find_by_id(&reservation_id, executor).await?
                    .filter(|record| {
                        record.account_id == account_id
                            && record.consumed_amount == Amount::zero()
                            && record.released_amount == Amount::zero()
                    })
                    .ok_or("no-charge fixture requires a matching unconsumed reservation")?;
                let mut execution = db.supplier_api_order_executions()
                    .find_by_id(&reservation.basis.execution_group_id, executor).await?
                    .filter(|group| group.supplier_id == account.identity.supplier_id)
                    .ok_or("no-charge fixture requires a matching supplier order execution")?;
                let order = db.supplier_fulfillment_orders().find_by_id(&execution.base.id, executor).await?
                    .filter(|order| order.external_order_no.is_none() && order.connection_id.as_ref() == execution.connection_id)
                    .ok_or("no-charge fixture requires an order that was never submitted")?;
                execution.ensure_unsent_for_purchase_change()?;
                if !matches!(execution.stage, ApiOrderStage::AwaitingSetup | ApiOrderStage::Stopped) {
                    return Err("no-charge fixture expected an unsent execution awaiting setup".into());
                }
                execution.stage = ApiOrderStage::Stopped;
                execution.blocker = Some("ERP integration fixture stopped before vendor submission".into());
                db.supplier_api_order_executions().update(&mut execution, executor).await?;

                let earliest = order.base.created_at.min(execution.base.created_at).min(reservation.base.created_at);
                let since = Instant::try_from_unix_secs(i64::try_from(earliest.saturating_sub(1))?)?;
                let through = Instant::from_unix_secs(Instant::now().unix_secs());
                let window = FundsScanWindow { since, through };
                let process = SupplierDepositService::new(db.clone());
                let checkpoint = process.begin_funds_scan(&account_id, &format!("it-no-charge-{reservation_id}"), window, executor).await?;
                let page = FundsEvidencePage {
                    window, requested_cursor: checkpoint.cursor.clone(), next_cursor: None, complete: true, observed_at: through,
                    source_revision: Some("erp-it-no-charge-verified".into()), observations: vec![],
                };
                process.save_funds_page(&checkpoint.base.id, checkpoint.base.version, page, executor).await?;
                let checkpoint = process.finish_funds_scan(&checkpoint.base.id, executor).await?;
                Ok(json!({"covered_from":since.unix_secs(),"covered_until":through.unix_secs(),"scan_id":checkpoint.base.id}))
            })
        })
        .await
}

async fn write_fault(db: &Database, target: WriteTarget, enabled: bool) -> Result<Value> {
    let collection = match target {
        WriteTarget::PurchaseOrders => "purchase_orders",
        WriteTarget::PayableEntries => "payable_entries",
    };
    let collections = db.run_command(doc! {"listCollections":1,"filter":{"name":collection}}).await?;
    let options = collections
        .get_document("cursor")?
        .get_array("firstBatch")?
        .first()
        .and_then(Bson::as_document)
        .ok_or("fault fixture collection missing")?
        .get_document("options")?;
    let marker = doc! {"__erp_it_finance_fault":true};
    if let Ok(previous) = options.get_document("validator")
        && !previous.is_empty()
        && previous != &marker
    {
        return Err("fault fixture found an unrelated collection validator".into());
    }
    let validator = if enabled {
        marker
    } else {
        doc! {}
    };
    let level = if enabled { "moderate" } else { "strict" };
    db.run_command(doc! {
        "collMod":collection,"validator":validator,"validationLevel":level,"validationAction":"error"
    })
    .await?;
    Ok(json!({"enabled":enabled}))
}

const BANK_ACTOR: &str = "erp-it-supplier-bank-fixture";

async fn prepare_banks(db: Database, supplier_id: String, codec: Arc<SensitiveDataCodec>) -> Result<Value> {
    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                let supplier = db
                    .supplier_accounts()
                    .find_by_id(&supplier_id, executor)
                    .await?
                    .filter(|supplier| supplier.stable.status == SupplierAccountStatus::Active)
                    .ok_or("supplier bank fixture requires an active supplier")?;
                let repository = db.party_bank_accounts();
                let existing =
                    repository.list_current_on(&supplier.party_id, BusinessDate::today(), executor).await?;
                let [default] = existing.as_slice() else {
                    return Err("supplier bank fixture requires precisely one active bank account".into());
                };
                if !default.is_default {
                    return Err("supplier bank fixture requires an original default bank account".into());
                }
                let mut banks = Vec::new();
                for (name, account_number) in
                    [("集成测试银行 A", "99900001235"), ("集成测试银行 C", "99900001236")]
                {
                    let id = id_generator::next_id();
                    let mut bank = PartyBankAccount::new(
                        PartyBankAccountId::new(&id),
                        PartyBankAccountData {
                            bank_account_no: format!("IT-{id}"),
                            party_id: supplier.party_id.clone(),
                            account_name: default.account_name.clone(),
                            bank_name: name.to_owned(),
                            bank_branch_name: None,
                            bank_routing_number: None,
                            account_number: account_number.to_owned(),
                            valid_from: default.valid_from,
                            valid_to: None,
                            status: EffectiveRecordStatus::Active,
                            is_default: false,
                        },
                        codec.fingerprint_key(),
                        BANK_ACTOR,
                    )?;
                    bank.account_number_ciphertext = codec.encrypt(account_number)?;
                    repository.create(&bank, executor).await?;
                    banks.push(id);
                }
                Ok(json!({"frozen_id":banks[0],"default_id":default.base.id,"alternate_id":banks[1]}))
            })
        })
        .await
}

async fn switch_default(db: Database, supplier_id: String, old: String, new: String) -> Result<Value> {
    if old == new {
        return Err("switch fixture needs separate bank accounts".into());
    }
    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                let supplier = db
                    .supplier_accounts()
                    .find_by_id(&supplier_id, executor)
                    .await?
                    .filter(|supplier| supplier.stable.status == SupplierAccountStatus::Active)
                    .ok_or("supplier bank fixture requires an active supplier")?;
                let repository = db.party_bank_accounts();
                let current =
                    repository.list_current_on(&supplier.party_id, BusinessDate::today(), executor).await?;
                let original = PartyBankAccount::resolve_current_default(&current)?
                    .filter(|bank| bank.base.id == old)
                    .ok_or("bank fixture original default does not match")?;
                let mut replacement = current
                    .iter()
                    .find(|bank| bank.base.id == new && bank.created_by == BANK_ACTOR && !bank.is_default)
                    .cloned()
                    .ok_or("bank fixture replacement is not a prepared active account")?;
                let mut original = original.clone();
                for (bank, is_default) in [(&mut original, false), (&mut replacement, true)] {
                    bank.update(
                        PartyBankAccountUpdate {
                            valid_to: FieldUpdate::Unchanged,
                            status: None,
                            is_default: Some(is_default),
                        },
                        BANK_ACTOR,
                    )?;
                    repository.update(bank, executor).await?;
                }
                Ok(json!({"default_id":replacement.base.id}))
            })
        })
        .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeedDepositAccount {
    supplier_id: String,
    payer_party_id: String,
}

pub(super) async fn seed_deposit(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(command): Json<SeedDepositAccount>,
) -> Response {
    let db_name = match state.fixture_db_name(&headers, &lease_id) {
        Ok(db_name) => db_name,
        Err(response) => return response,
    };
    match open_empty_account(state.client.database(&db_name), command).await {
        Ok(account_id) => json_response(StatusCode::OK, json!({"ok":true,"data":{"account_id":account_id}})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok":false,"error":error.to_string()}))
        },
    }
}

async fn open_empty_account(db: Database, command: SeedDepositAccount) -> Result<String> {
    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move {
                let payer = db
                    .parties()
                    .find_by_id(&command.payer_party_id, executor)
                    .await?
                    .filter(|party| {
                        party.stable.status == PartyStatus::Active && party.company_profile.is_some()
                    })
                    .ok_or("fixture payer is not an active company in this lease")?;
                let supplier = db
                    .supplier_accounts()
                    .find_by_id(&command.supplier_id, executor)
                    .await?
                    .filter(|supplier| supplier.stable.status == SupplierAccountStatus::Active)
                    .ok_or("fixture supplier is not active in this lease")?;
                let payer_id = payer.base.id;
                let supplier_id = supplier.base.id;
                let operation_key = format!("erp-it-existing-deposit:{payer_id}:{supplier_id}");
                let identity = DepositAccountIdentity {
                    payer_party_id: payer_id,
                    supplier_id,
                    external_account_ref: "erp-it-existing-deposit-account".to_owned(),
                    currency: DepositCurrency::CNY,
                };
                let account = SupplierDepositService::new(db.clone())
                    .open_account(&operation_key, identity, executor)
                    .await?;
                Ok(account.base.id)
            })
        })
        .await
}
