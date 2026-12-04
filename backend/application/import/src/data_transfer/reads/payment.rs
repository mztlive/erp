use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use application_core::AuditActor;
use erp_app::wiring::finance_posting_ports;
use erp_core::common::time::BusinessDate;
use erp_core::ids::{PartyId, WorkItemId};
use erp_core::money::Amount;
use erp_finance::dto::payable::RevealPaymentRecipientRequest;
use erp_finance::entity::payable::{PaymentRequestExecutionMethod, PurchasePaymentRequestLine};
use erp_finance_posting::finance_posting::payable::PurchasePaymentRequestProcess;
use erp_party::repository::prelude::*;
use erp_party::{PartyExt, SensitiveDataCodec};
use erp_permissions::{party, payable};
use erp_read_finance::finance::payment_request::{
    PaymentRequestCurrentLine, PurchasePaymentRequestReadService, PurchasePaymentRequestView,
};
use erp_read_workbench::workbench::TaskQueue;
use erp_workflow::dto::work_item::WorkItemScope;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::service::work_item::read::WorkItemSearchParams;
use erp_workflow::{WorkItemListParams, WorkItemView};
use persistence_core::{Executor, Transactional};
use serde_json::{Value, json};

use super::invoice::{format_bank_label, select_default_bank};
use super::{Application, Error, Result, input};

pub(super) async fn task_page(state: &Application, query: &Value, actor: &AuditActor) -> Result<Value> {
    let page = TaskQueue::tasks_only(state.db(), state.authorization())
        .work_item_search(task_params(query)?, actor.clone())
        .await?;
    Ok(json!({
        "total": page.total,
        "scope_version": page.scope_version,
        "queue_context_id": page.queue_context_id,
        "items": page.items.iter().map(task_row).collect::<Vec<_>>()
    }))
}

fn task_row(row: &WorkItemView) -> Value {
    json!({
        "id": row.id,
        "work_item_type": row.work_item_type,
        "business_object_type": row.business_object_type,
        "business_object_id": row.business_object_id,
        "subject_version": row.subject_version,
        "task_version": row.task_version,
        "type_label": row.work_item_type.label(),
        "status_label": row.status.label(),
        "priority_label": row.priority.label(),
        "owner_user": row.owner_user,
        "owner_organization": row.owner_organization,
        "created_at": row.created_at,
        "due_at": row.due_at,
    })
}

fn task_params(query: &Value) -> Result<WorkItemSearchParams> {
    let mut base: WorkItemListParams = input(query)?;
    if base.scope != WorkItemScope::Mine {
        return Err(Error::export_payment_queue_required());
    }
    base.work_item_type = Some(WorkItemType::SupplierPaymentExecution);
    base.current_work_item_id = None;
    let filters = match &query["filters"] {
        Value::Null => None,
        Value::String(value) => Some(value.clone()),
        Value::Object(_) => Some(query["filters"].to_string()),
        _ => return Err(Error::invalid_workbench_filters()),
    };
    Ok(WorkItemSearchParams { base, filters })
}

pub(super) async fn task_detail(
    state: &Application,
    task: &Value,
    reveal: bool,
    actor: &AuditActor,
) -> Result<Value> {
    let task_id = required_str(task, "id", Error::payment_task_id_missing)?;
    let request_id = required_str(task, "business_object_id", Error::payment_request_id_missing)?;
    let subject_version =
        required_str(task, "subject_version", Error::payment_task_submission_version_missing)?;
    let task_version = required_str(task, "task_version", Error::payment_task_version_missing)?;

    let read_service = PurchasePaymentRequestReadService::new(state.db(), state.authorization());
    let work_item_auth = Arc::new(state.work_item_authorization());
    let view = read_service.task_context(actor, task_id, work_item_auth.clone()).await?;

    if view.request.base.id != request_id
        || view.request.submission_version.to_string() != subject_version
        || view.request.work_item_id.as_deref() != Some(task_id)
        || !view.allowed_actions.iter().any(|action| action == "PAY")
    {
        return Err(Error::payment_request_changed(&view.request.request_no));
    }

    let process = PurchasePaymentRequestProcess::new(
        state.db(),
        finance_posting_ports(state.db(), state.rbac(), state.authorization(), state.return_finance()),
    );

    let (recipient, recipient_fp) = match &view.request.data.execution_method {
        PaymentRequestExecutionMethod::BankTransfer => {
            let frozen = view
                .request
                .payee_account
                .as_ref()
                .ok_or_else(|| Error::payment_destination_missing(&view.request.request_no))?;
            let reveal_req = RevealPaymentRecipientRequest {
                work_item_id: WorkItemId::new(task_id),
                expected_task_version: task_version.to_owned(),
                expected_bank_account_id: frozen.account_id.clone(),
                expected_bank_account_version: frozen.version,
            };
            if reveal {
                let codec = state.sensitive_data();
                let revealed = process.reveal_account(request_id, reveal_req, actor, codec.as_ref()).await?;
                let fp = json!({
                    "account_id": revealed.bank_account_id,
                    "account_version": frozen.version,
                    "account_name": revealed.account_name,
                    "bank_name": revealed.bank_name,
                    "bank_branch_name": revealed.bank_branch_name,
                    "bank_routing_number": revealed.bank_routing_number,
                });
                let data = json!({
                    "account_name": revealed.account_name,
                    "account_number": revealed.account_number,
                    "bank_name": revealed.bank_name,
                    "bank_branch_name": revealed.bank_branch_name.unwrap_or_default(),
                    "bank_routing_number": revealed.bank_routing_number.unwrap_or_default(),
                });
                (data, fp)
            } else {
                let snapshot =
                    read_service.authorize_reveal(actor, request_id, &reveal_req, work_item_auth).await?;
                let fp = json!({
                    "account_id": snapshot.account_id,
                    "account_version": snapshot.version,
                    "account_name": snapshot.account_name,
                    "bank_name": snapshot.bank_name,
                    "bank_branch_name": view.payee_bank_meta.as_ref().and_then(|meta| meta.bank_branch_name.clone()),
                    "bank_routing_number": view.payee_bank_meta.as_ref().and_then(|meta| meta.bank_routing_number.clone()),
                });
                (json!({}), fp)
            }
        },
        PaymentRequestExecutionMethod::SupplierDeposit { account_id } => {
            let deposit = view.request.require_deposit_account(account_id)?;
            (
                json!({}),
                json!({
                    "deposit_account_id": deposit.account_id,
                    "external_account_ref": deposit.identity.external_account_ref,
                }),
            )
        },
    };

    let credits = process.supplier_credits(request_id, actor).await?;
    let available_credit_amount = sum_amounts(credits.iter().map(|credit| credit.available()))?;
    let mut credit_fp: Vec<Value> = credits
        .iter()
        .map(|credit| json!({"id": credit.base.id, "v": credit.base.version, "a": credit.available()}))
        .collect();
    credit_fp.sort_by(|left, right| left["id"].as_str().cmp(&right["id"].as_str()));

    let (payer_bank, payer_bank_fp) =
        if matches!(view.request.data.execution_method, PaymentRequestExecutionMethod::BankTransfer) {
            load_payer_company_bank(state, &PartyId::new(&view.request.payer_party_id), reveal, actor).await?
        } else {
            (json!({}), Value::Null)
        };

    build_detail_json(
        &view,
        recipient,
        recipient_fp,
        payer_bank,
        payer_bank_fp,
        available_credit_amount,
        credit_fp,
    )
}

async fn load_payer_company_bank(
    state: &Application,
    party_id: &PartyId,
    reveal: bool,
    actor: &AuditActor,
) -> Result<(Value, Value)> {
    let state = state.clone();
    let party_id = party_id.clone();
    let actor = actor.clone();
    state
        .db()
        .client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(
                async move { load_payer_company_bank_tx(&state, &party_id, reveal, &actor, executor).await },
            )
        })
        .await
}

async fn load_payer_company_bank_tx(
    state: &Application,
    party_id: &PartyId,
    reveal: bool,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<(Value, Value)> {
    let db = state.db();
    let auth = state.authorization();
    let codec: Arc<SensitiveDataCodec> = state.sensitive_data();
    let Some(party) = db.parties().find_party(party_id, executor).await? else {
        return Ok((json!({}), Value::Null));
    };
    let Some(company) = party.company_profile.as_ref() else {
        return Ok((json!({}), Value::Null));
    };
    let bank_accounts =
        db.party_bank_accounts().list_current_on(party_id, BusinessDate::today(), executor).await?;
    let bank_rec = select_default_bank(&bank_accounts);
    let can_reveal = auth.has_permission(actor, &party::BANK_ACCOUNT_DETAIL, executor).await?
        && auth.has_permission(actor, &payable::PAYMENT_RECIPIENT_REVEAL, executor).await?;
    let bank_name = bank_rec
        .map(format_bank_label)
        .filter(|value| !value.is_empty())
        .or_else(|| company.bank_name.clone())
        .unwrap_or_default();
    let account_number = match (bank_rec, can_reveal, reveal) {
        (Some(rec), true, true) if !rec.account_number_ciphertext.is_empty() => {
            codec.decrypt(&rec.account_number_ciphertext)?
        },
        _ => String::new(),
    };
    let fp = json!({
        "party_version": party.base.version,
        "bank_name": bank_name,
        "bank_account": if can_reveal {
            bank_rec.map(|r| json!({"id": r.base.id, "v": r.base.version, "h": r.account_number_query_hmac}))
        } else {
            None
        },
    });
    Ok((json!({"bank_name": bank_name, "account_number": account_number}), fp))
}

fn build_detail_json(
    view: &PurchasePaymentRequestView,
    recipient: Value,
    recipient_fp: Value,
    payer_bank: Value,
    payer_bank_fp: Value,
    available_credit_amount: Amount,
    credit_fp: Vec<Value>,
) -> Result<Value> {
    let request = &view.request;
    let paid_amount = sum_amounts(request.lines.iter().map(|line| line.paid_amount))?;
    let closed_amount = sum_amounts(request.lines.iter().map(|line| line.closed_amount))?;
    let remaining_amount = request.total_amount.checked_sub(paid_amount).checked_sub(closed_amount);
    let used_credit_amount = sum_amounts(view.credit_uses.iter().map(|credit_use| credit_use.amount))?;

    let current_by_payable: HashMap<&str, &PaymentRequestCurrentLine> =
        view.current_lines.iter().map(|line| (line.payable_account_id.as_str(), line)).collect();

    let mut term_labels = Vec::new();
    let mut seen_terms = BTreeSet::new();
    let mut purchase_nos = Vec::new();
    let mut line_rows = Vec::with_capacity(request.lines.len());
    let mut line_fps = Vec::with_capacity(request.lines.len());

    for line in &request.lines {
        let preview = &line.source_snapshot.purchase_preview;
        let purchase_no = preview
            .get("purchase_no")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&line.purchase_order_id);
        purchase_nos.push(purchase_no.to_owned());

        let term = payment_term_label(&line.payment_terms);
        if seen_terms.insert(term.clone()) {
            term_labels.push(term.clone());
        }

        let current = current_by_payable.get(line.payable_account_id.as_str()).copied();
        let (sales_nos, customer_names) = extract_sales_refs(line);
        let summary = summarize_purchase_preview(preview);
        let remaining = line.remaining();
        let gross = current.map_or(line.gross_total, |c| c.current_gross_total);
        let settled = current.map_or(line.settled_total, |c| c.current_settled_total);
        let open = current.map_or(line.open_total, |c| c.current_open_total);
        let receiving = current.map(|c| receiving_progress_label(&c.receiving_progress)).unwrap_or("");

        line_rows.push(json!({
            "purchase_no": purchase_no,
            "payment_term_name": term,
            "remaining_amount": remaining,
            "requested_amount": line.requested_amount,
            "paid_amount": line.paid_amount,
            "closed_amount": line.closed_amount,
            "current_gross_total": gross,
            "current_settled_total": settled,
            "current_open_total": open,
            "receiving_progress_label": receiving,
            "sales_order_nos": sales_nos,
            "customer_names": customer_names,
            "purchase_summary": summary,
        }));
        line_fps.push(json!({
            "payable_account_id": line.payable_account_id,
            "purchase_revision_id": line.purchase_revision_id,
            "remaining_amount": remaining,
            "paid_amount": line.paid_amount,
            "closed_amount": line.closed_amount,
            "current_gross_total": gross,
            "current_settled_total": settled,
            "current_open_total": open,
            "receiving_progress": receiving,
        }));
    }

    let execution_method_type = match request.data.execution_method {
        PaymentRequestExecutionMethod::BankTransfer => "bank_transfer",
        PaymentRequestExecutionMethod::SupplierDeposit { .. } => "supplier_deposit",
    };
    let deposit_account_ref = request
        .deposit_account
        .as_ref()
        .map(|deposit| deposit.identity.external_account_ref.as_str())
        .unwrap_or_default();

    let request_json = json!({
        "id": request.base.id,
        "work_item_id": request.work_item_id,
        "request_no": request.request_no,
        "status_label": request.status.label(),
        "execution_method_type": execution_method_type,
        "execution_method_label": request.data.execution_method.label(),
        "payer_party_name": request.payer_party_name,
        "supplier_name": view.supplier_name,
        "desired_payment_date": request.data.desired_payment_date,
        "total_amount": request.total_amount,
        "paid_amount": paid_amount,
        "closed_amount": closed_amount,
        "remaining_amount": remaining_amount,
        "used_credit_amount": used_credit_amount,
        "payment_terms_summary": term_labels.join("；"),
        "purchase_orders_summary": purchase_nos.join("；"),
        "reason": request.data.reason,
        "applicant_name": view.created_by_name.as_deref().unwrap_or_default(),
        "deposit_account_ref": deposit_account_ref,
    });
    let fingerprint = json!({
        "request_id": request.base.id,
        "request_version": request.base.version,
        "submission_version": request.submission_version,
        "status": request.status,
        "execution_method_type": execution_method_type,
        "remaining_amount": remaining_amount,
        "used_credit_amount": used_credit_amount,
        "available_credit_amount": available_credit_amount,
        "credits": credit_fp,
        "recipient": recipient_fp,
        "payer_bank": payer_bank_fp,
        "lines": line_fps,
    });

    Ok(json!({
        "fingerprint": fingerprint,
        "request": request_json,
        "recipient": recipient,
        "payer_bank": payer_bank,
        "available_credit_amount": available_credit_amount,
        "lines": line_rows,
    }))
}

fn required_str<'a>(value: &'a Value, key: &str, error: impl FnOnce() -> Error) -> Result<&'a str> {
    value[key].as_str().filter(|item| !item.is_empty()).ok_or_else(error)
}

fn sum_amounts(values: impl IntoIterator<Item = Amount>) -> Result<Amount> {
    let mut total = Amount::zero().to_decimal();
    for value in values {
        total = total.checked_add(value.to_decimal()).ok_or_else(Error::payment_sum_out_of_range)?;
    }
    Ok(Amount::try_from(total)?)
}

fn payment_term_label(terms: &Value) -> String {
    if let Some(name) =
        terms.get("payment_term_name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
    {
        return name.to_owned();
    }
    let Some(code) =
        terms.get("payment_term_code").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
    else {
        return "未标注付款条件".into();
    };
    match code.to_uppercase().as_str() {
        "PREPAY_100" | "PREPAY-100" => "先款 100%".into(),
        "PREPAY_50" | "PREPAY-50" => "先款 50%".into(),
        "PREPAY_30" | "PREPAY-30" => "先款 30%".into(),
        "CASH_ON_APPROVAL" | "CASH-ON-APPROVAL" => "现结（审批通过日）".into(),
        "POSTPAY_NET15" | "POSTPAY-NET15" | "NET15" => "货到 15 天".into(),
        "POSTPAY_NET30" | "POSTPAY-NET30" | "NET30" => "货到 30 天".into(),
        "CONTRACT" => "按合同约定".into(),
        _ => code.to_owned(),
    }
}

fn receiving_progress_label(raw: &str) -> &'static str {
    match raw.trim().to_uppercase().as_str() {
        "NONE" => "未开始",
        "PARTIAL" => "部分完成",
        "COMPLETED" => "已完成",
        _ => "",
    }
}

fn extract_sales_refs(line: &PurchasePaymentRequestLine) -> (String, String) {
    let mut sales_nos = Vec::new();
    let mut seen_sales = BTreeSet::new();
    let mut customers = Vec::new();
    let mut seen_customers = BTreeSet::new();

    for source in &line.source_snapshot.sales_sources {
        let preview = &source.preview;
        if let Some(no) = preview
            .get("sales_no")
            .or_else(|| preview.get("sales_order_no"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            && seen_sales.insert(no.to_owned())
        {
            sales_nos.push(no.to_owned());
        }
        if let Some(customer) =
            preview.get("customer_name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
            && seen_customers.insert(customer.to_owned())
        {
            customers.push(customer.to_owned());
        }
    }
    (sales_nos.join("；"), customers.join("；"))
}

fn summarize_purchase_preview(preview: &Value) -> String {
    let Some(lines) = preview.get("lines").and_then(Value::as_array) else {
        return String::new();
    };
    let mut items = Vec::new();
    for line in lines.iter().take(5) {
        if let Some(expense) = line.get("expense").filter(|value| value.is_object()) {
            let category = match expense
                .get("category")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_uppercase()
                .as_str()
            {
                "LOGISTICS" => "物流",
                "PRINTING" => "印刷",
                "PACKAGING" => "包装",
                _ => "费用",
            };
            let description =
                expense.get("description").and_then(Value::as_str).map(str::trim).unwrap_or_default();
            if !description.is_empty() {
                items.push(format!("{category}：{description}"));
                continue;
            }
        }
        if let Some(product) =
            line.get("product_name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
        {
            items.push(product.to_owned());
        } else if line
            .get("line_type")
            .and_then(Value::as_str)
            .is_some_and(|value| value.eq_ignore_ascii_case("LOGISTICS_FEE"))
        {
            items.push("物流费用".into());
        }
    }
    let summary = items.join("、");
    if lines.len() > 5 && !summary.is_empty() { format!("{summary} 等{}项", lines.len()) } else { summary }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payment_task_query_requires_mine_scope_and_forces_payment_execution_type() {
        let query = task_params(&json!({
            "scope": "mine",
            "work_item_type": "SALES_INVOICE_EXECUTION",
            "work_item_ids": ["wi-1"],
            "q": "FK-1",
            "filters": {"blocked": false},
            "page": 1
        }))
        .unwrap();
        assert_eq!(query.base.scope, WorkItemScope::Mine);
        assert_eq!(query.base.work_item_type, Some(WorkItemType::SupplierPaymentExecution));
        assert_eq!(query.base.current_work_item_id, None);
        assert_eq!(query.base.q.as_deref(), Some("FK-1"));

        for bad_scope in ["history", "managed", "started"] {
            assert!(task_params(&json!({"scope": bad_scope})).is_err());
        }
    }

    #[test]
    fn payment_helpers_format_terms_progress_and_purchase_summaries() {
        assert_eq!(payment_term_label(&json!({"payment_term_name": "月结30天"})), "月结30天");
        assert_eq!(payment_term_label(&json!({"payment_term_code": "PREPAY_100"})), "先款 100%");
        assert_eq!(payment_term_label(&json!({})), "未标注付款条件");
        assert_eq!(receiving_progress_label("NONE"), "未开始");
        assert_eq!(receiving_progress_label("PARTIAL"), "部分完成");
        assert_eq!(receiving_progress_label("COMPLETED"), "已完成");

        let preview = json!({
            "lines": [
                {"product_name": "中秋礼盒"},
                {"line_type": "LOGISTICS_FEE", "expense": {"category": "LOGISTICS", "description": "顺丰冷链"}}
            ]
        });
        assert_eq!(summarize_purchase_preview(&preview), "中秋礼盒、物流：顺丰冷链");
    }
}
