use super::*;
use crate::cases::commerce::fixtures::SalesFixture;
use crate::cases::finance::{assign_home_department, provision_account};

const STATEMENTS: &str = "/admin/supplier-settlement-statements";
const REVIEWER: &str = "it-original-refund-reviewer";

fn confirm_settlement(
    session: &TestSession,
    setup: &SupplierSetup,
    supplier: &str,
    order: &str,
    item: &str,
    date: &str,
) -> Result<String> {
    setup.send(session,"POST","/admin/supplier-settlement-source-evidence",Some(&json!({
        "request_id":"it-refund-original-source","idempotency_key":"it-refund-original-source",
        "supplier_id":supplier,"period_start":date,"period_end":date,"period_policy_id":"calendar-month",
        "period_policy_version":"1","timezone":"Asia/Shanghai","source_version":1,
        "external_bill_no":"IT-REFUND-ORIGINAL-BILL","external_bill_version":"1",
        "external_bill_evidence_reference_id":"it-refund-original-bill-evidence",
        "lines":[{"supplier_fulfillment_order_id":order,"supplier_fulfillment_item_id":item,
            "evidence_reference_ids":["it-refund-original-line-evidence"],"freight_gross":"0.00","freight_net":"0.00","freight_tax":"0.00",
            "service_fee_gross":"0.00","service_fee_net":"0.00","service_fee_tax":"0.00",
            "supplier_billed_gross":"11.30","supplier_billed_net":"10.00","supplier_billed_tax":"1.30"}]
    })),200)?;
    let created = setup.send(session,"POST",STATEMENTS,Some(&json!({
        "request_id":"it-refund-create-statement","idempotency_key":"it-refund-create-statement","action":"CREATE",
        "supplier_id":supplier,"period_start":date,"period_end":date,
    })),200)?;
    let statement = &created["data"]["statement"];
    expect_field(statement, "erp_amount", &json!("11.30"))?;
    let id = string(statement, "id")?;
    let path = format!("{STATEMENTS}/{id}");
    let reviewer = provision_account(
        session,
        &setup.admin,
        REVIEWER,
        &[
            "supplier_settlement_statement:detail",
            "supplier_settlement_statement:confirm",
            "work_item:list",
            "work_item:detail",
        ],
    )?;
    assign_home_department(session, &setup.admin, &reviewer)?;
    let submitted = setup.send(session,"POST",&format!("{path}/review-submissions"),Some(&json!({
        "action":"SUBMIT_REVIEW","statement_id":id,"expected_lock_version":statement["version"],
        "subject_hash":statement["subject_hash"],"refresh_cutoff_policy_id":statement["refresh_cutoff_policy_id"],
        "expected_refresh_cutoff_policy_version":statement["refresh_cutoff_policy_version"],"reviewer_user_id":reviewer,
        "operation_id":"it-refund-submit-review","idempotency_key":"it-refund-submit-review",
    })),200)?;
    let work_id = string(&submitted["data"], "work_item_id")?;
    let token = session.login(REVIEWER, session.admin_password())?;
    let work = session.request("GET", &format!("/admin/work-items/{work_id}"), Some(&token), None, 200)?;
    expect_field(&work["data"], "status", &json!("OPEN"))?;
    let pending = setup.send(session, "GET", &path, None, 200)?;
    let pending = &pending["data"]["statement"];
    let confirmation = session.request("POST",&format!("{path}/review-decisions"),Some(&token),Some(&json!({
        "work_item_id":work_id,"expected_task_version":work["data"]["task_version"],"expected_subject_version":pending["subject_hash"],
        "decision":{"statement_id":id,"expected_lock_version":pending["version"],"action":"CONFIRM","operation_id":"it-refund-confirm-review"},
        "idempotency_key":"it-refund-confirm-review"
    })),200)?;
    expect_field(&confirmation["data"], "result_status", &json!("CONFIRMED"))?;
    let payable = string(&confirmation["data"], "payable_account_id")?;
    let confirmed = setup.send(session, "GET", &path, None, 200)?;
    expect_field(&confirmed["data"]["statement"], "payable_account_id", &json!(payable))?;
    Ok(id.to_owned())
}

pub(in crate::cases::supplier) fn refund_with_original_cost(
    case: &Case,
    session: &TestSession,
) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let sale = sales.create_effective("IT-SALE-ORIGINAL-SUPPLIER-REFUND", 1)?;
    sales.base.drain_resource_grants()?;
    let setup = SupplierSetup {
        admin: sales.base.token.clone(),
        maintainer_id: sales.base.account.clone(),
        company_id: sales.company_id.clone(),
        org_id: sales.base.org_id.clone(),
    };
    let made = super::super::offerings::physical_supplier(&setup, session)?;
    let supplier_id = string(&made["data"], "supplier_id")?.to_owned();
    let offering = super::super::offerings::offering_with_price(
        session,
        &setup,
        &supplier_id,
        string(&sales.sku, "id")?,
        "ORIGINAL-SUPPLIER-REFUND",
        PRICE,
    )?;
    let adapter = session.supplier_fixture_setup("legacy", &supplier_id, &setup.maintainer_id)?;
    let fixture = OrderFixture {
        supplier: setup,
        supplier_id,
        connection_id: string(&adapter, "connection_id")?.into(),
        revision_id: string(&offering, "revision_id")?.into(),
        external_order: string(&adapter, "external_order")?.into(),
    };
    let placed = fixture.create_order(session, NUMBER)?;
    let id = string(&placed, "id")?;
    let detail = check_original_order(&fixture, session, id)?;
    let item = string(&detail["items"][0], "id")?;
    let completed =
        session.supplier_catalog_fixture(json!({"operation":"record_completed_order","order_id":id}))?;
    let statement = confirm_settlement(
        session,
        &fixture.supplier,
        &fixture.supplier_id,
        id,
        item,
        string(&completed, "completed_date")?,
    )
    .map_err(|error| format!("CSV_BLOCKED original supplier payable settlement fixture: {error}"))?;
    let payable_query =
        json!({"operation":"settlement_payable","order_id":id,"item_id":item,"statement_id":statement});
    let payable = session
        .supplier_catalog_fixture(payable_query.clone())
        .map_err(|error| format!("CSV_BLOCKED original settlement payable readback: {error}"))?;
    expect_field(&payable, "original_amount", &json!("11.30"))?;
    expect_field(&payable, "open_total", &json!("11.30"))?;
    expect_field(&payable, "settled_total", &json!("0.00"))?;

    let registered = fixture.supplier.send(session,"POST","/admin/cost-entries",Some(&json!({
        "cost_type":"product","cost_stage":"actual","cost_scope":"non_voucher_fulfillment","supplier_id":fixture.supplier_id,
        "gross_amount":"11.30","net_amount":"10.00","tax_amount":"1.30","tax_inclusion":true,"input_tax_rate":"0.13",
        "occurred_at":completed["completed_at"],"source_fact_type":"supplier_fulfillment","source_document_id":id,
        "source_line_id":item,"source_version":"1","evidence_attachment_id":sales.evidence_id,
        "allocations":[{"sales_order_id":string(&sale,"id")?,"allocated_gross_amount":"11.30","allocated_net_amount":"10.00"}]
    })),200).map_err(|error| format!("CSV_BLOCKED original supplier cost and sales allocation fixture: {error}"))?;
    let cost = &registered["data"];
    expect_field(cost, "source_document_id", &json!(id))?;
    expect_field(cost, "source_line_id", &json!(item))?;
    let [allocation] = array(cost, "allocations")? else {
        return Err("expected one cost allocation for original refund".into());
    };
    expect_field(allocation, "allocated_gross_amount", &json!("11.30"))?;
    let refund_request = fixture.supplier.send(session,"POST",&format!("{ORDERS}/{id}/refund"),Some(&json!({
        "request_id":"it-post-original-supplier-refund","lines":[{"supplier_fulfillment_item_id":item,"quantity":"1","amount":"11.30"}],
        "comment":"测试原履约退款"
    })),200).map_err(|error| format!("CSV_BLOCKED original supplier refund action fixture: {error}"))?;
    expect_field(&refund_request["data"]["action"], "action_type", &json!("REFUND"))?;
    let action_id = string(&refund_request["data"]["action"], "id")?;
    let vars = [
        ("supplier_order_id", id),
        ("supplier_order_item_id", item),
        ("cost_entry_id", string(cost, "id")?),
        ("cost_allocation_id", string(allocation, "id")?),
        ("payable_entry_id", string(&payable, "original_entry_id")?),
        ("external_refund_no", "IT-ORIGINAL-SUPPLIER-REFUND"),
        ("external_event_id", action_id),
        ("evidence_reference", sales.evidence_id.as_str()),
    ];
    let recorded = response(case, session, Some(&fixture.supplier.admin), &vars)?;
    let repeated = response(case, session, Some(&fixture.supplier.admin), &vars)?;
    expect_field(&repeated, "data", &recorded["data"])?;
    expect_field(&recorded["data"], "refund_amount", &json!("11.30"))?;
    expect_field(&recorded["data"]["allocations"][0], "payable_reduction_amount", &json!("11.30"))?;
    let current = fixture.detail(session, id)?;
    expect_field(&current["order"], "refund_status", &json!("REFUNDED"))?;
    expect_field(&current, "refund_facts", &json!([recorded["data"]]))?;
    let reduced = session.supplier_catalog_fixture(payable_query)?;
    expect_field(&reduced, "open_total", &json!("0.00"))?;
    let reductions = array(&reduced, "entries")?
        .iter()
        .filter(|entry| entry["direction"] == "decrease")
        .collect::<Vec<_>>();
    let [entry] = reductions.as_slice() else {
        return Err(format!("expected one original payable reduction: {reduced}").into());
    };
    expect_field(entry, "amount", &json!("11.30"))
}
