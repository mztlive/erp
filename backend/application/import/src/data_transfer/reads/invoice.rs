use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::BusinessDate;
use erp_core::ids::PartyId;
use erp_finance::dto::receivable::InvoiceRequestQuery;
use erp_finance::repository::ReceivableExt;
use erp_identity::AccessControlExt;
use erp_identity::repository::prelude::*;
use erp_party::repository::prelude::*;
use erp_party::{AddressType, PartyAddress, PartyBankAccount, PartyContact, PartyExt, SensitiveDataCodec};
use erp_permissions::{customer, party, payable};
use erp_query_error::Error as FundsError;
use erp_read_finance::finance::funds_scope::ScopedInvoiceRequestRow;
use erp_read_workbench::workbench::TaskQueue;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::service::work_item::read::WorkItemSearchParams;
use erp_workflow::{ErrorCode, WorkItemListParams, WorkItemView};
use persistence_core::{Executor, Transactional};
use serde_json::{Value, json};

use super::{Application, Error, Result, customer_access, funds_access, input, output};

pub(super) async fn request_page(state: &Application, query: &Value, actor: &AuditActor) -> Result<Value> {
    let query: InvoiceRequestQuery = input(query)?;
    let page = funds_access(state.db(), state.authorization()).request_list_scoped(&query, actor).await?;
    Ok(json!({"total": page.total, "scope_version": page.scope_version,
        "empty_reason": page.empty_reason,
        "items": page.items.iter().map(request_row).collect::<Result<Vec<_>>>()?}))
}

pub(super) async fn task_page(state: &Application, query: &Value, actor: &AuditActor) -> Result<Value> {
    let page = TaskQueue::tasks_only(state.db(), state.authorization())
        .work_item_search(task_params(query)?, actor.clone())
        .await?;
    Ok(json!({"total": page.total, "scope_version": page.scope_version,
        "queue_context_id": page.queue_context_id, "items": page.items.iter().map(task_row).collect::<Vec<_>>()}))
}

fn task_row(row: &WorkItemView) -> Value {
    json!({"id": row.id, "work_item_type": row.work_item_type, "task_version": row.task_version,
        "receivable_account_id": row.business_object_id, "type_label": row.work_item_type.label(), "status_label": row.status.label(),
        "priority_label": row.priority.label(),
        "owner_user": row.owner_user, "owner_organization": row.owner_organization,
        "created_at": row.created_at, "due_at": row.due_at, "completed_at": row.completed_at,
        "closed_at": row.closed_at})
}

fn task_params(query: &Value) -> Result<WorkItemSearchParams> {
    let mut base: WorkItemListParams = input(query)?;
    base.work_item_type = Some(WorkItemType::SalesInvoiceExecution);
    base.current_work_item_id = None;
    let filters = match &query["filters"] {
        Value::Null => None,
        Value::String(value) => Some(value.clone()),
        Value::Object(_) => Some(query["filters"].to_string()),
        _ => return Err(Error::invalid_workbench_filters()),
    };
    Ok(WorkItemSearchParams { base, filters })
}

pub(super) async fn linked_request(
    state: &Application,
    work_item_id: &str,
    receivable_account_id: &str,
    reveal: bool,
    actor: &AuditActor,
) -> Result<Option<Value>> {
    let result = funds_access(state.db(), state.authorization())
        .request_detail_for_work_item_scoped(work_item_id, receivable_account_id, actor)
        .await;
    let request = match result {
        Ok(request) => request,
        Err(
            FundsError::NotFound(_)
            | FundsError::Forbidden(_)
            | FundsError::Coded(ErrorCode::ResourceAuthorizationNotReady),
        ) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let Some(request) = request else {
        return Ok(None);
    };
    if request.data.work_item_id.as_deref() != Some(work_item_id) {
        return Err(Error::linked_invoice_request_changed());
    }
    let (profile, profile_fingerprint) = enrich_request(state, &request.data, reveal, actor).await?;
    Ok(Some(json!({
        "data": request_row(&request.data)?,
        "profile": profile,
        "profile_fingerprint": profile_fingerprint,
        "scope_version": request.scope_version,
    })))
}

pub(super) async fn request_enrichment(
    state: &Application,
    request_id: &str,
    reveal: bool,
    actor: &AuditActor,
) -> Result<Option<Value>> {
    let detail = match funds_access(state.db(), state.authorization())
        .request_detail_scoped(request_id, actor)
        .await
    {
        Ok(detail) => detail,
        Err(
            FundsError::NotFound(_)
            | FundsError::Forbidden(_)
            | FundsError::Coded(ErrorCode::ResourceAuthorizationNotReady),
        ) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let (profile, profile_fingerprint) = enrich_request(state, &detail.data, reveal, actor).await?;
    Ok(Some(json!({
        "profile": profile,
        "profile_fingerprint": profile_fingerprint,
        "scope_version": detail.scope_version,
    })))
}

fn request_row(row: &ScopedInvoiceRequestRow) -> Result<Value> {
    let mut result = output(row)?;
    result["status_label"] = json!(row.status.label());
    result["remaining_amount"] = json!(
        row.amount
            .checked_sub(row.invoiced_amount)
            .checked_sub(row.closed_amount)
            .max(erp_core::money::Amount::zero())
    );
    for (index, line) in row.data.lines.iter().enumerate() {
        result["data"]["lines"][index]["line_amount"] = json!(line.gross_amount()?);
    }
    Ok(result)
}

async fn enrich_request(
    state: &Application,
    row: &ScopedInvoiceRequestRow,
    reveal: bool,
    actor: &AuditActor,
) -> Result<(Value, Value)> {
    let state = state.clone();
    let row = row.clone();
    let actor = actor.clone();
    state
        .db()
        .client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move { enrich_request_tx(&state, &row, reveal, &actor, executor).await })
        })
        .await
}

async fn enrich_request_tx(
    state: &Application,
    row: &ScopedInvoiceRequestRow,
    reveal: bool,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<(Value, Value)> {
    let db = state.db();
    let auth = state.authorization();
    let codec = state.sensitive_data();
    let today = BusinessDate::today();

    let mut user_ids = vec![row.applicant_user_id.clone()];
    if let Some(handler) = &row.handler_user_id {
        user_ids.push(handler.clone());
    }
    user_ids.sort();
    user_ids.dedup();
    let names = db.accounts().names_by_ids(&user_ids, executor).await?;
    let applicant_name = names.get(&row.applicant_user_id).cloned().unwrap_or_default();
    let handler_name =
        row.handler_user_id.as_deref().and_then(|id| names.get(id)).cloned().unwrap_or_default();

    let stored_request = db.sales_invoice_requests().find_by_id(&row.id, executor).await?;
    let order = db.sales_orders().find_by_id(&row.sales_order_id, executor).await?;
    let revision = match order.as_ref().and_then(|order| order.current_revision_id()) {
        Some(revision_id) => db
            .sales_order_revisions()
            .find_by_id(revision_id.as_ref(), executor)
            .await?
            .filter(|rev| rev.sales_order_id.as_ref() == row.sales_order_id),
        None => None,
    };

    let customer_name =
        revision.as_ref().map(|rev| rev.customer_snapshot.customer_name.clone()).unwrap_or_default();
    let contract_no = revision
        .as_ref()
        .and_then(|rev| rev.contract_snapshot.as_ref())
        .map(|contract| contract.contract_no.clone())
        .unwrap_or_default();
    let project_name = revision.as_ref().and_then(|rev| rev.project_name.clone()).unwrap_or_default();
    let invoice_type = revision
        .as_ref()
        .map(|rev| rev.invoice_requirement_snapshot.invoice_type.trim().to_owned())
        .unwrap_or_default();
    let tax_point = revision
        .as_ref()
        .map(|rev| format_tax_point(&rev.invoice_requirement_snapshot.tax_point))
        .unwrap_or_default();

    let can_bank_detail = auth.has_permission(actor, &party::BANK_ACCOUNT_DETAIL, executor).await?;
    let can_bank_reveal =
        can_bank_detail && auth.has_permission(actor, &payable::PAYMENT_RECIPIENT_REVEAL, executor).await?;
    let can_customer_sensitive = auth.has_permission(actor, &customer::SENSITIVE_REVEAL, executor).await?;
    let can_contact_detail = auth.has_permission(actor, &party::CONTACT_DETAIL, executor).await?;
    let can_contact_reveal = can_contact_detail
        && can_customer_sensitive
        && auth.has_permission(actor, &party::CONTACT_REVEAL, executor).await?;
    let can_address_detail = auth.has_permission(actor, &party::ADDRESS_DETAIL, executor).await?;
    let can_address_reveal = can_address_detail
        && can_customer_sensitive
        && auth.has_permission(actor, &party::ADDRESS_REVEAL, executor).await?;

    // 销方资料：仅读取来源销售单结算主体对应的我方公司开票资料。
    let (seller_profile, seller_fp) = match revision.as_ref().map(|rev| &rev.settlement_party_id) {
        Some(seller_party_id) => {
            load_seller_company_profile(
                &db,
                codec.as_ref(),
                seller_party_id,
                today,
                can_bank_reveal,
                reveal,
                executor,
            )
            .await?
        },
        None => (SellerProfile::default(), Value::Null),
    };

    // 购方补充资料：必须先通过客户对象范围校验，再按字段详情与敏感揭示权限读取并审计。
    let (buyer_profile, buyer_fp) = if let Some(stored) = &stored_request {
        let can_read_customer = customer_access(db.clone(), auth.clone())
            .require_with(actor.clone(), &customer::DETAIL, stored.customer_id.as_ref(), executor)
            .await
            .is_ok();
        if can_read_customer {
            load_buyer_party_profile(
                &db,
                codec.as_ref(),
                &stored.counterparty_party_id,
                today,
                BuyerPermissions {
                    bank_detail: can_bank_detail,
                    bank_reveal: can_customer_sensitive && can_bank_reveal,
                    contact_detail: can_contact_detail,
                    contact_reveal: can_contact_reveal,
                    address_reveal: can_address_reveal,
                },
                reveal,
                actor,
                executor,
            )
            .await?
        } else {
            (BuyerProfile::default(), Value::Null)
        }
    } else {
        (BuyerProfile::default(), Value::Null)
    };

    let profile = json!({
        "customer_name": customer_name,
        "contract_no": contract_no,
        "project_name": project_name,
        "invoice_type": invoice_type,
        "tax_point": tax_point,
        "applicant_name": applicant_name,
        "handler_name": handler_name,
        "seller_address": seller_profile.address,
        "seller_telephone": seller_profile.telephone,
        "seller_bank_name": seller_profile.bank_name,
        "seller_bank_account_number": seller_profile.bank_account_number,
        "buyer_address": buyer_profile.address,
        "buyer_telephone": buyer_profile.telephone,
        "buyer_bank_name": buyer_profile.bank_name,
        "buyer_bank_account_number": buyer_profile.bank_account_number,
        "buyer_email": buyer_profile.email,
    });
    let fingerprint = json!({
        "sales_revision_id": revision.as_ref().map(|rev| rev.base.id.as_str()),
        "customer_name": customer_name,
        "contract_no": contract_no,
        "project_name": project_name,
        "invoice_type": invoice_type,
        "tax_point": tax_point,
        "applicant_name": applicant_name,
        "handler_name": handler_name,
        "seller": seller_fp,
        "buyer": buyer_fp,
    });
    Ok((profile, fingerprint))
}

#[derive(Default)]
struct SellerProfile {
    address: String,
    telephone: String,
    bank_name: String,
    bank_account_number: String,
}

#[derive(Default)]
struct BuyerProfile {
    address: String,
    telephone: String,
    bank_name: String,
    bank_account_number: String,
    email: String,
}

struct BuyerPermissions {
    bank_detail: bool,
    bank_reveal: bool,
    contact_detail: bool,
    contact_reveal: bool,
    address_reveal: bool,
}

async fn load_seller_company_profile(
    db: &mongodb::Database,
    codec: &SensitiveDataCodec,
    party_id: &PartyId,
    today: BusinessDate,
    can_bank_reveal: bool,
    reveal: bool,
    executor: &mut dyn Executor,
) -> Result<(SellerProfile, Value)> {
    let Some(party) = db.parties().find_party(party_id, executor).await? else {
        return Ok((SellerProfile::default(), Value::Null));
    };
    let Some(company) = party.company_profile.as_ref() else {
        return Ok((SellerProfile::default(), Value::Null));
    };
    let (contacts, addresses, _, bank_accounts) =
        db.party().load_current_facts(party_id, today, executor).await?;

    let address_rec = select_registered_address(&addresses);
    let contact_rec = select_default_contact(&contacts);
    let bank_rec = select_default_bank(&bank_accounts);

    let address = match (address_rec, reveal) {
        (Some(rec), true) if !rec.address_ciphertext.is_empty() => codec.decrypt(&rec.address_ciphertext)?,
        _ => String::new(),
    };
    let telephone = match contact_rec {
        Some(rec) => {
            if let Some(phone) = rec.telephone.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                phone.to_owned()
            } else if reveal && !rec.mobile_ciphertext.is_empty() {
                codec.decrypt(&rec.mobile_ciphertext)?
            } else {
                String::new()
            }
        },
        None => String::new(),
    };
    let bank_name = bank_rec
        .map(format_bank_label)
        .filter(|value| !value.is_empty())
        .or_else(|| company.bank_name.clone())
        .unwrap_or_default();
    let bank_account_number = match (bank_rec, can_bank_reveal, reveal) {
        (Some(rec), true, true) if !rec.account_number_ciphertext.is_empty() => {
            codec.decrypt(&rec.account_number_ciphertext)?
        },
        _ => String::new(),
    };

    let fp = json!({
        "party_id": party.base.id,
        "party_version": party.base.version,
        "address": address_rec.map(|r| json!({"id": r.base.id, "v": r.base.version, "h": r.address_query_hmac})),
        "contact": contact_rec.map(|r| json!({"id": r.base.id, "v": r.base.version, "t": r.telephone, "h": r.mobile_query_hmac})),
        "bank_name": bank_name,
        "bank_account": if can_bank_reveal {
            bank_rec.map(|r| json!({"id": r.base.id, "v": r.base.version, "h": r.account_number_query_hmac}))
        } else {
            None
        },
    });
    Ok((SellerProfile { address, telephone, bank_name, bank_account_number }, fp))
}

#[allow(clippy::too_many_arguments)]
async fn load_buyer_party_profile(
    db: &mongodb::Database,
    codec: &SensitiveDataCodec,
    party_id: &PartyId,
    today: BusinessDate,
    permissions: BuyerPermissions,
    reveal: bool,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<(BuyerProfile, Value)> {
    let (contacts, addresses, _, bank_accounts) =
        db.party().load_current_facts(party_id, today, executor).await?;
    let mut profile = BuyerProfile::default();

    let address_rec = if permissions.address_reveal { select_registered_address(&addresses) } else { None };
    if let Some(rec) = address_rec
        && reveal
        && !rec.address_ciphertext.is_empty()
    {
        profile.address = codec.decrypt(&rec.address_ciphertext)?;
        let audit = actor.clone().resource_log(
            "customer_sensitive.reveal",
            "customer_sensitive",
            rec.base.id.clone(),
        )?;
        persist_log(db, &audit, executor).await?;
    }

    let contact_rec = if permissions.contact_detail { select_default_contact(&contacts) } else { None };
    let email_rec = if permissions.contact_detail {
        contact_rec.filter(|rec| rec.email.as_deref().is_some_and(|e| !e.trim().is_empty())).or_else(|| {
            contacts.iter().find(|rec| rec.email.as_deref().is_some_and(|e| !e.trim().is_empty()))
        })
    } else {
        None
    };
    if let Some(rec) = email_rec {
        profile.email = rec.email.as_deref().map(str::trim).unwrap_or_default().to_owned();
    }
    let mut mobile_fp = Value::Null;
    if let Some(rec) = contact_rec {
        if let Some(phone) = rec.telephone.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            profile.telephone = phone.to_owned();
        } else if permissions.contact_reveal && !rec.mobile_ciphertext.is_empty() {
            mobile_fp = json!({"id": rec.base.id, "v": rec.base.version, "h": rec.mobile_query_hmac});
            if reveal {
                profile.telephone = codec.decrypt(&rec.mobile_ciphertext)?;
                let audit = actor.clone().resource_log(
                    "customer_sensitive.reveal",
                    "customer_sensitive",
                    rec.base.id.clone(),
                )?;
                persist_log(db, &audit, executor).await?;
            }
        }
    }

    let bank_rec = if permissions.bank_detail { select_default_bank(&bank_accounts) } else { None };
    if let Some(rec) = bank_rec {
        profile.bank_name = format_bank_label(rec);
        if permissions.bank_reveal && !rec.account_number_ciphertext.is_empty() && reveal {
            profile.bank_account_number = codec.decrypt(&rec.account_number_ciphertext)?;
            let audit = actor.clone().resource_log(
                "customer_sensitive.reveal",
                "customer_sensitive",
                rec.base.id.clone(),
            )?;
            persist_log(db, &audit, executor).await?;
        }
    }

    let fp = json!({
        "address": address_rec.map(|r| json!({"id": r.base.id, "v": r.base.version, "h": r.address_query_hmac})),
        "email": profile.email,
        "telephone_plain": contact_rec.and_then(|r| r.telephone.as_deref()).map(str::trim),
        "mobile_reveal": mobile_fp,
        "bank_name": profile.bank_name,
        "bank_account": if permissions.bank_reveal {
            bank_rec.map(|r| json!({"id": r.base.id, "v": r.base.version, "h": r.account_number_query_hmac}))
        } else {
            None
        },
    });
    Ok((profile, fp))
}

pub(super) fn select_registered_address(addresses: &[PartyAddress]) -> Option<&PartyAddress> {
    addresses
        .iter()
        .find(|item| item.address_type == AddressType::Registered && item.is_default)
        .or_else(|| addresses.iter().find(|item| item.address_type == AddressType::Registered))
}

pub(super) fn select_default_contact(contacts: &[PartyContact]) -> Option<&PartyContact> {
    contacts.iter().find(|item| item.is_default).or_else(|| contacts.first())
}

pub(super) fn select_default_bank(accounts: &[PartyBankAccount]) -> Option<&PartyBankAccount> {
    accounts.iter().find(|item| item.is_default).or_else(|| accounts.first())
}

pub(super) fn format_bank_label(account: &PartyBankAccount) -> String {
    let bank = account.bank_name.trim();
    let branch = account.bank_branch_name.as_deref().map(str::trim).unwrap_or_default();
    if branch.is_empty() || bank == branch {
        bank.to_owned()
    } else if bank.is_empty() {
        branch.to_owned()
    } else {
        format!("{bank}{branch}")
    }
}

pub(super) fn format_tax_point(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.ends_with('%') {
        return trimmed.to_owned();
    }
    let Some((int_part, frac_part)) = parse_unsigned_decimal(trimmed) else {
        return trimmed.to_owned();
    };
    let int_trimmed = int_part.trim_start_matches('0');
    let is_fraction_below_one = int_trimmed.is_empty() && frac_part.chars().any(|c| c != '0');
    let formatted = if is_fraction_below_one {
        let mut padded = frac_part.to_owned();
        while padded.len() < 2 {
            padded.push('0');
        }
        let whole = padded[..2].trim_start_matches('0');
        let whole = if whole.is_empty() { "0" } else { whole };
        let rem = padded[2..].trim_end_matches('0');
        if rem.is_empty() { whole.to_owned() } else { format!("{whole}.{rem}") }
    } else {
        let whole = if int_trimmed.is_empty() { "0" } else { int_trimmed };
        let rem = frac_part.trim_end_matches('0');
        if rem.is_empty() { whole.to_owned() } else { format!("{whole}.{rem}") }
    };
    format!("{formatted}%")
}

fn parse_unsigned_decimal(text: &str) -> Option<(&str, &str)> {
    let mut parts = text.split('.');
    let int_part = parts.next()?;
    let frac_part = parts.next().unwrap_or("");
    if parts.next().is_some()
        || (int_part.is_empty() && frac_part.is_empty())
        || !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((int_part, frac_part))
}

#[cfg(test)]
mod tests {
    use erp_finance::entity::receivable::InvoiceRequestStatus;
    use erp_workflow::dto::work_item::WorkItemScope;
    use erp_workflow::service::work_item::read::WorkspaceFilters;

    use super::*;

    #[test]
    fn invoice_task_query_keeps_scope_and_applied_filters_but_forces_invoice_kind() {
        for (scope, expected) in [
            ("mine", WorkItemScope::Mine),
            ("history", WorkItemScope::History),
            ("managed", WorkItemScope::Managed),
        ] {
            let query = task_params(&json!({"scope": scope, "work_item_type": "BUSINESS_EXCEPTION",
                "current_work_item_id": "not-a-filter", "q": " SO-1 ", "handler_user_ids": "u1,u2",
                "work_item_ids": ["wi-1"],
                "filters": {"sales_orders": ["so"], "blocked": true}, "page": 2,
                "queue_context_id": "queue", "scope_version": "version"}))
            .unwrap();
            assert_eq!(query.base.scope, expected);
            assert_eq!(query.base.work_item_type, Some(WorkItemType::SalesInvoiceExecution));
            assert_eq!(query.base.current_work_item_id, None);
            assert_eq!(query.base.q.as_deref(), Some(" SO-1 "));
            assert_eq!(query.base.handler_user_ids.as_deref(), Some("u1,u2"));
            assert_eq!(query.base.page, Some(2));
            assert_eq!(query.base.queue_context_id.as_deref(), Some("queue"));
            assert_eq!(query.base.scope_version.as_deref(), Some("version"));
            let filters = WorkspaceFilters::parse(query.filters.as_deref()).unwrap();
            assert_eq!(filters.sales_orders, ["so"]);
            assert!(filters.blocked);
        }
    }

    #[test]
    fn invoice_export_projection_uses_the_domain_rounded_line_amount() {
        let row = ScopedInvoiceRequestRow {
            id: "request".into(),
            version: 1,
            request_no: "KP-1".into(),
            receivable_account_id: "receivable".into(),
            sales_order_id: "sales".into(),
            sales_order_no: "SO-1".into(),
            status: InvoiceRequestStatus::Approved,
            created_at: 1,
            applicant_user_id: "applicant".into(),
            handler_user_id: None,
            work_item_id: None,
            amount: "12.34".parse().unwrap(),
            data: serde_json::from_value(json!({"amount":"12.34", "invoice_title":"购方",
                "tax_number":"001", "invoice_content":"服务", "reason":"开票",
                "lines":[{"content":"服务", "quantity":"1", "unit_price":"12.345"}]}))
            .unwrap(),
            invoiced_amount: "0".parse().unwrap(),
            closed_amount: "0".parse().unwrap(),
            close_reason: None,
            can_close: true,
            permission_limited: false,
            sales_owner_user_id: None,
            business_org_unit_id: None,
        };
        let projection = request_row(&row).unwrap();
        assert_eq!(projection["data"]["lines"][0]["line_amount"], "12.34");
        assert_eq!(projection["data"]["lines"][0]["unit_price"], "12.345");
        assert_eq!(projection["data"]["tax_number"], "001");
        assert_eq!(projection["remaining_amount"], "12.34");

        let mut closed = row;
        closed.status = InvoiceRequestStatus::Closed;
        closed.closed_amount = "12.34".parse().unwrap();
        closed.close_reason = Some("退货释放额度".into());
        closed.can_close = false;
        let closed_projection = request_row(&closed).unwrap();
        assert_eq!(closed_projection["status_label"], "已关闭");
        assert_eq!(closed_projection["remaining_amount"], "0.00");
    }

    #[test]
    fn tax_point_formats_decimal_and_percentage_values_consistently() {
        assert_eq!(format_tax_point("0.13"), "13%");
        assert_eq!(format_tax_point("0.06"), "6%");
        assert_eq!(format_tax_point("0.015"), "1.5%");
        assert_eq!(format_tax_point("13"), "13%");
        assert_eq!(format_tax_point("6%"), "6%");
        assert_eq!(format_tax_point("0"), "0%");
        assert_eq!(format_tax_point(""), "");
    }

    #[test]
    fn invoice_task_query_rejects_unsupported_scope_and_non_query_filters() {
        assert!(task_params(&json!({"scope": "started"})).is_err());
        assert!(task_params(&json!({"scope": "mine", "filters": []})).is_err());
    }
}
