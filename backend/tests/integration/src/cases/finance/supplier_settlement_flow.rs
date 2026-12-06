//! Settlement evidence, draft review, and final accounts payable from completed supplier fulfillment.

use serde_json::{Value, json};

use crate::cases::supplier::fulfilled_for_settlement;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::{
    array, assign_home_department, data, doc_request, expect_money, expected_error, field_error, nonempty,
    provision_account, scenario, with_finance_write_fault,
};

const STATEMENTS: &str = "/admin/supplier-settlement-statements";
const SOURCES: &str = "/admin/supplier-settlement-source-evidence";
const REVIEWER: &str = "finance-settlement-reviewer";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("supplier_settlement", id, contract, run)).collect()
}

struct Settlement<'a> {
    session: &'a TestSession,
    admin: String,
    supplier: String,
    order: String,
    item: String,
    date: String,
}

impl<'a> Settlement<'a> {
    fn new(session: &'a TestSession) -> Result<Self> {
        let fixture = fulfilled_for_settlement(session)?;
        let order = nonempty(&fixture.detail["order"], "id")?;
        let item = nonempty(&fixture.detail["items"][0], "id")?;
        expect_field(&fixture.detail["order"], "connection_id", &json!(fixture.connection_id))?;
        let completed = session.supplier_catalog_fixture(json!({
            "operation":"record_completed_order","order_id":order,
        }))?;
        let date = nonempty(&completed, "completed_date")?;
        let admin = session.login_admin()?;
        let read =
            data(session, &admin, "GET", &format!("/admin/supplier-fulfillment-orders/{order}"), None)?;
        expect_field(&read["order"], "fulfillment_status", &json!("COMPLETED"))?;
        expect_field(&read["order"], "completed_at", &completed["completed_at"])?;
        expect_field(&read["items"][0], "id", &json!(item))?;
        Ok(Self { session, admin, supplier: fixture.supplier_id, order, item, date })
    }

    fn source_command(&self, version: u64, target: &str) -> Value {
        let (billed_gross, billed_net, billed_tax, service_fee) = match target {
            "matched-review" => ("100.00", "98.70", "1.30", "88.70"),
            "difference" => ("12.30", "11.00", "1.30", "0.00"),
            _ => ("11.30", "10.00", "1.30", "0.00"),
        };
        json!({
            "request_id":format!("erp-it-supplier-source-{version}"),"idempotency_key":format!("erp-it-supplier-source-{version}"),
            "supplier_id":self.supplier,"period_start":self.date,"period_end":self.date,
            "period_policy_id":"calendar-month","period_policy_version":"1","timezone":"Asia/Shanghai",
            "source_version":version,"external_bill_no":"ERP-IT-SETTLEMENT-BILL","external_bill_version":version.to_string(),
            "external_bill_evidence_reference_id":"erp-it-supplier-bill-evidence",
            "lines":[{
                "supplier_fulfillment_order_id":self.order,"supplier_fulfillment_item_id":self.item,
                "evidence_reference_ids":["erp-it-supplier-line-evidence"],"freight_gross":"0.00","freight_net":"0.00","freight_tax":"0.00",
                "service_fee_gross":service_fee,"service_fee_net":service_fee,"service_fee_tax":"0.00",
                "supplier_billed_gross":billed_gross,"supplier_billed_net":billed_net,"supplier_billed_tax":billed_tax,
            }],
        })
    }

    fn record(&self, version: u64, target: &str) -> Result<Value> {
        let response =
            data(self.session, &self.admin, "POST", SOURCES, Some(&self.source_command(version, target)))?;
        self.verify_source(&response, version)?;
        Ok(response)
    }

    fn verify_source(&self, row: &Value, version: u64) -> Result<()> {
        expect_field(row, "supplier_id", &json!(self.supplier))?;
        expect_field(row, "source_version", &json!(version))?;
        expect_field(row, "line_count", &json!(1))?;
        nonempty(row, "source_hash")?;
        nonempty(row, "id")?;
        Ok(())
    }

    fn latest(&self) -> Result<Value> {
        data(
            self.session,
            &self.admin,
            "GET",
            &format!(
                "{SOURCES}?supplier_id={}&period_start={}&period_end={}",
                self.supplier, self.date, self.date
            ),
            None,
        )
    }

    fn detail(&self, id: &str) -> Result<Value> {
        data(self.session, &self.admin, "GET", &format!("{STATEMENTS}/{id}"), None)
    }

    fn verify_payable(&self, statement: &str, present: bool) -> Result<()> {
        let page = data(
            self.session,
            &self.admin,
            "GET",
            &format!(
                "/admin/payable-accounts?source_document_id={statement}&source_type=supplier_settlement"
            ),
            None,
        )?;
        expect_field(&page, "total", &json!(u64::from(present)))?;
        let rows = array(&page["items"], "linked settlement payables")?;
        if !present {
            return expect_field(&page, "items", &json!([]));
        }
        let [row] = rows else {
            return Err(format!("expected one payable for {statement}: {page}").into());
        };
        let id = nonempty(row, "id")?;
        let payable = data(self.session, &self.admin, "GET", &format!("/admin/payable-accounts/{id}"), None)?;
        expect_field(&payable, "source_document_id", &json!(statement))?;
        expect_field(&payable, "supplier_id", &json!(self.supplier))?;
        expect_money(&payable, "gross_total", "100.00")?;
        let [entry] = array(&payable["entries"], "settlement source payable entries")? else {
            return Err(format!("expected one payable entry for {statement}: {payable}").into());
        };
        expect_field(entry, "source_document_id", &json!(statement))?;
        expect_field(entry, "entry_type", &json!("original"))?;
        expect_field(entry, "direction", &json!("increase"))?;
        expect_money(entry, "amount", "100.00")
    }
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = Settlement::new(session)
        .map_err(|error| format!("CSV_BLOCKED completed supplier order fixture: {error}"))?;
    let admin = &fixture.admin;
    let mut vars = vec![
        ("supplier_id", fixture.supplier.as_str()),
        ("settlement_period_start", fixture.date.as_str()),
        ("settlement_period_end", fixture.date.as_str()),
        ("period_policy_id", "calendar-month"),
        ("period_policy_version", "1"),
        ("external_bill_no", "ERP-IT-SETTLEMENT-BILL"),
        ("bill_evidence_reference", "erp-it-supplier-bill-evidence"),
        ("supplier_order_id", fixture.order.as_str()),
        ("supplier_order_item_id", fixture.item.as_str()),
        ("line_evidence_reference", "erp-it-supplier-line-evidence"),
        ("operation_id", "erp-it-supplier-source-1"),
        ("operation_key", "erp-it-supplier-source-1"),
    ];
    match case.id.as_str() {
        "TC_1492" | "TC_3340" | "TC_3341" => {
            let first = if case.id == "TC_1492" { None } else { Some(fixture.record(1, "matched")?) };
            let response = doc_request(session, case, admin, &vars)?;
            if case.id == "TC_3341" {
                expected_error(&response, "CONFLICT")?;
            } else {
                expect_field(&response, "success", &json!(true))?;
                fixture.verify_source(&response["data"], 1)?;
            }
            let expected = first.as_ref().unwrap_or(&response["data"]);
            if case.id == "TC_3340" {
                expect_field(&response, "data", expected)?;
            }
            let latest = fixture.latest()?;
            if &latest != expected {
                return Err(format!("settlement source changed after request: {latest}").into());
            }
            return Ok(());
        },
        "TC_1490" => {
            let first = fixture.record(1, "matched")?;
            let second = fixture.record(2, "matched")?;
            if first["id"] == second["id"] || first["source_hash"] == second["source_hash"] {
                return Err(
                    "distinct settlement source versions did not produce separate immutable identities"
                        .into(),
                );
            }
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            return expect_field(&response, "data", &second);
        },
        _ => {},
    }
    let target = match case.id.as_str() {
        "TC_1488" | "TC_1493" | "TC_1494" | "TC_3342" | "TC_3465" | "TC_3466" => "matched-review",
        "TC_1498" | "TC_1500" | "TC_1501" | "TC_1502" => "difference",
        _ => "matched",
    };
    let source = fixture
        .record(1, target)
        .map_err(|error| format!("CSV_BLOCKED statement source fixture: {error}"))?;
    vars[10].1 = "erp-it-supplier-statement-1";
    vars[11].1 = "erp-it-supplier-statement-1";
    let created = if case.id == "TC_1485" {
        let response = doc_request(session, case, admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(session,admin,"POST",STATEMENTS,Some(&json!({
            "request_id":"erp-it-supplier-statement-1","idempotency_key":"erp-it-supplier-statement-1","action":"CREATE",
            "supplier_id":fixture.supplier,"period_start":fixture.date,"period_end":fixture.date,
        }))).map_err(|error| format!("CSV_BLOCKED settlement draft fixture: {error}"))?
    };
    expect_field(&created, "item_count", &json!(1))?;
    expect_field(&created, "difference_count", &json!(u64::from(target == "difference")))?;
    let statement = &created["statement"];
    let id = nonempty(statement, "id")?;
    expect_field(statement, "supplier_id", &json!(fixture.supplier))?;
    expect_field(statement, "source_snapshot_hash", &source["source_hash"])?;
    expect_field(statement, "version", &json!(1))?;
    let detail = fixture.detail(&id)?;
    let [item] = array(&detail["items"], "settlement source items")? else {
        return Err(format!("expected one settlement item: {detail}").into());
    };
    expect_field(item, "statement_id", &json!(id))?;
    expect_field(item, "supplier_fulfillment_item_id", &json!(fixture.item))?;
    let item_id = nonempty(item, "id")?;
    vars.extend([("statement_id", id.as_str()), ("statement_item_id", item_id.as_str())]);
    match case.id.as_str() {
        "TC_1485" => fixture.verify_payable(&id, false),
        "TC_1483" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let page = &response["data"];
            expect_field(page, "total", &json!(1))?;
            nonempty(page, "scope_version")?;
            expect_field(&page["items"][0], "id", &json!(id))?;
            expect_field(&page["items"][0], "supplier_id", &json!(fixture.supplier))
        },
        "TC_1487" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let result = &response["data"];
            expect_field(&result["statement"], "id", &json!(id))?;
            expect_money(&result["statement"], "erp_amount", "11.30")?;
            expect_money(&result["statement"], "supplier_amount", "11.30")?;
            expect_field(result, "differences", &json!([]))?;
            expect_field(result, "items", &detail["items"])
        },
        "TC_1499" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "total", &json!(1))?;
            let row = &response["data"]["items"][0];
            expect_field(row, "id", &json!(item_id))?;
            expect_field(row, "statement_id", &json!(id))?;
            expect_money(row, "erp_calculated_amount", "11.30")
        },
        "TC_1489" | "TC_3338" => {
            let new_source = fixture.record(2, "matched")?;
            let hash = nonempty(statement, "source_snapshot_hash")?;
            vars.push(("source_snapshot_hash", &hash));
            vars[10].1 = "erp-it-settlement-refresh";
            vars[11].1 = "erp-it-settlement-refresh";
            let response = doc_request(session, case, admin, &vars)?;
            let after = fixture.detail(&id)?;
            if case.id == "TC_3338" {
                expected_error(&response, "CONFLICT")?;
                expect_field(&after["statement"], "source_snapshot_hash", &json!(hash))?;
                expect_field(&after, "items", &detail["items"])?;
                return expect_field(&after, "differences", &detail["differences"]);
            }
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "item_count", &json!(1))?;
            expect_field(&response["data"], "difference_count", &json!(0))?;
            expect_field(&after["statement"], "source_snapshot_hash", &new_source["source_hash"])?;
            expect_field(&after["statement"], "id", &json!(id))
        },
        "TC_1495" | "TC_3343" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let voided = &response["data"];
            expect_field(voided, "status", &json!("VOIDED"))?;
            expect_field(&fixture.detail(&id)?["statement"], "status", &json!("VOIDED"))?;
            if case.id == "TC_3343" {
                let replay = doc_request(session, case, admin, &vars)?;
                expect_field(&replay["data"], "id", &json!(id))?;
                expect_field(&replay["data"], "version", &voided["version"])?;
                return Ok(());
            }
            let audit = data(
                session,
                admin,
                "GET",
                "/admin/audit-logs?action=supplier_settlement.void&success=true",
                None,
            )?;
            expect_field(&audit, "total", &json!(1))?;
            if voided.to_string().contains("测试结算资料撤回")
                || audit.to_string().contains("测试结算资料撤回")
            {
                Ok(())
            } else {
                Err("settlement was voided and audited, but its submitted reason is absent from the readback and audit".into())
            }
        },
        "TC_1496" | "TC_1497" | "TC_1498" => handover(case, &fixture, &id, &vars),
        "TC_1500" | "TC_1501" | "TC_1502" => difference(case, &fixture, &id, &detail, &vars),
        _ => review(case, &fixture, &id, statement),
    }
}

fn handover(case: &Case, fixture: &Settlement<'_>, id: &str, vars: &[(&str, &str)]) -> Result<()> {
    let (session, admin) = (fixture.session, fixture.admin.as_str());
    let user = provision_account(
        session,
        admin,
        "finance-settlement-owner",
        &[
            "supplier_settlement_statement:detail",
            "supplier_settlement_statement:update",
            "supplier_settlement_difference:update",
            "work_item:list",
            "work_item:detail",
        ],
    )?;
    assign_home_department(session, admin, &user)?;
    let mut vars = vars.to_vec();
    vars.push(("qualified_owner_id", &user));
    let response = doc_request(session, case, admin, &vars)?;
    expect_field(&response, "success", &json!(true))?;
    match case.id.as_str() {
        "TC_1497" => require_candidate(&response["data"], &user),
        _ => {
            let field = if case.id == "TC_1496" { "prepared_by" } else { "difference_handler_user_id" };
            expect_field(&response["data"], field, &json!(user))?;
            expect_field(&fixture.detail(id)?["statement"], field, &json!(user))
        },
    }
}

fn require_candidate(rows: &Value, id: &str) -> Result<()> {
    if array(rows, "qualified settlement candidates")?.iter().any(|row| row["user_id"] == id) {
        Ok(())
    } else {
        Err(format!("qualified settlement candidate {id} absent from {rows}").into())
    }
}

fn difference(
    case: &Case,
    fixture: &Settlement<'_>,
    id: &str,
    detail: &Value,
    vars: &[(&str, &str)],
) -> Result<()> {
    let [pending] = array(&detail["differences"], "settlement amount discrepancies")? else {
        return Err(format!("expected one amount difference: {detail}").into());
    };
    let diff = nonempty(pending, "id")?;
    let mut vars = vars.to_vec();
    vars.extend([
        ("difference_id", diff.as_str()),
        ("settlement_difference_reason_code", "BILL_ALIGNED"),
        ("difference_evidence_reference", "erp-it-settlement-difference-proof"),
    ]);
    let response = if case.id == "TC_1501" {
        let path = format!("/admin/supplier-settlement-differences/{diff}/evidence");
        let evidence = data(
            fixture.session,
            &fixture.admin,
            "POST",
            &path,
            Some(&json!({
                "request_id":"erp-it-register-settlement-decision-proof","idempotency_key":"erp-it-register-settlement-decision-proof",
                "statement_id":id,"difference_id":diff,"expected_difference_version":pending["version"],
                "evidence_reference_ids":["erp-it-settlement-difference-proof"],"comment":"补充测试来源凭证",
            })),
        )?;
        expect_field(
            &evidence["evidence"],
            "evidence_reference_ids",
            &json!(["erp-it-settlement-difference-proof"]),
        )?;
        let current = fixture.detail(id)?;
        let mut command: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
        command["expected_lock_version"] = current["statement"]["version"].clone();
        command["expected_difference_version"] = current["differences"][0]["version"].clone();
        fixture.session.request(
            &case.method,
            &bind_template(&case.url, &vars)?,
            Some(&fixture.admin),
            Some(&command),
            case.expected_status,
        )?
    } else {
        doc_request(fixture.session, case, &fixture.admin, &vars)?
    };
    expect_field(&response, "success", &json!(true))?;
    let after = fixture.detail(id)?;
    let after = &after["differences"][0];
    expect_field(after, "id", &json!(diff))?;
    match case.id.as_str() {
        "TC_1500" => {
            expect_field(&response["data"], "total", &json!(1))?;
            expect_field(&response["data"]["items"][0], "id", &json!(diff))?;
            expect_field(&response["data"]["items"][0], "statement_item_id", &pending["statement_item_id"])
        },
        "TC_1501" => {
            expect_field(after, "status", &json!("SUPPLIER_ACKNOWLEDGED"))?;
            let conclusion = nonempty(after, "resolution")?;
            if !conclusion.contains("erp-it-settlement-difference-proof") {
                return Err(format!("missing evidence in settlement resolution {conclusion}").into());
            }
            Ok(())
        },
        _ => {
            let proof = &after["evidence"][0];
            nonempty(proof, "evidence_id")?;
            expect_field(proof, "evidence_reference_ids", &json!(["erp-it-settlement-difference-proof"]))
        },
    }
}

fn review(case: &Case, fixture: &Settlement<'_>, id: &str, statement: &Value) -> Result<()> {
    let (session, admin) = (fixture.session, fixture.admin.as_str());
    let reviewer = provision_account(
        session,
        admin,
        REVIEWER,
        &[
            "supplier_settlement_statement:detail",
            "supplier_settlement_statement:confirm",
            "work_item:list",
            "work_item:detail",
        ],
    )?;
    assign_home_department(session, admin, &reviewer)?;
    let token = session.login(REVIEWER, session.admin_password())?;
    let path = format!("{STATEMENTS}/{id}");
    let options_path = format!("{path}/reviewer-options");
    let options = if case.id == "TC_1482" {
        let response = doc_request(session, case, admin, &[("statement_id", id)])?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(session, admin, "GET", &options_path, None)?
    };
    require_candidate(&options, &reviewer)?;
    if case.id == "TC_1482" {
        return Ok(());
    }
    fixture.verify_payable(id, false)?;
    expect_money(statement, "erp_amount", "100.00")?;
    expect_money(statement, "supplier_amount", "100.00")?;
    let submission = data(
        session,
        admin,
        "POST",
        &format!("{path}/review-submissions"),
        Some(&json!({
            "action":"SUBMIT_REVIEW","statement_id":id,"expected_lock_version":statement["version"],"subject_hash":statement["subject_hash"],
            "refresh_cutoff_policy_id":statement["refresh_cutoff_policy_id"],"expected_refresh_cutoff_policy_version":statement["refresh_cutoff_policy_version"],
            "reviewer_user_id":reviewer,"operation_id":"erp-it-submit-settlement-review","idempotency_key":"erp-it-submit-settlement-review",
        })),
    )?;
    let work_id = nonempty(&submission, "work_item_id")?;
    let work_path = format!("/admin/work-items/{work_id}");
    let first_task = data(session, &token, "GET", &work_path, None)?;
    expect_field(&first_task, "status", &json!("OPEN"))?;
    expect_field(&first_task, "owner_user_id", &json!(reviewer))?;
    let pending = fixture.detail(id)?;
    let pending = &pending["statement"];
    expect_field(pending, "status", &json!("PENDING_REVIEW"))?;
    let version = pending["version"].as_u64().ok_or("reviewing settlement lacks an integer version")?;
    if version <= 1 {
        return Err("sending to review did not advance the settlement version".into());
    }
    fixture.verify_payable(id, false)?;
    if case.id == "TC_1488" {
        return expect_field(&first_task, "subject_version", &pending["subject_hash"]);
    }
    if case.id == "TC_3342" {
        let response = session.request(
            "POST",
            &format!("{path}/void"),
            Some(admin),
            Some(&json!({
                "version":version,"reason":"测试结算资料撤回",
            })),
            case.expected_status,
        )?;
        expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
        expect_field(&fixture.detail(id)?["statement"], "status", &json!("PENDING_REVIEW"))?;
        return expect_field(&data(session, &token, "GET", &work_path, None)?, "status", &json!("OPEN"));
    }
    let mut command = json!({
        "work_item_id":work_id,"expected_task_version":first_task["task_version"],"expected_subject_version":pending["subject_hash"],
        "decision":{"statement_id":id,"expected_lock_version":if case.id == "TC_3465" { 1 } else { version },
            "action":"CONFIRM","operation_id":"erp-it-decide-settlement-review"},
        "idempotency_key":"erp-it-decide-settlement-review",
    });
    if case.id == "TC_1494" {
        command.as_object_mut().ok_or("expected a settlement review object")?.remove("work_item_id");
    }
    let endpoint = bind_template(&case.url, &[("statement_id", id)])?;
    if case.id == "TC_3466" {
        let rejected = with_finance_write_fault(session, "payable_entries", || {
            session.request(&case.method, &endpoint, Some(&token), Some(&command), case.expected_status)
        })?;
        expected_error(&rejected, "INTERNAL_ERROR")?;
        let after = fixture.detail(id)?;
        expect_field(&after, "statement", pending)?;
        expect_field(&after["statement"], "status", &json!("PENDING_REVIEW"))?;
        let rolled_back_task = data(session, &token, "GET", &work_path, None)?;
        expect_field(&rolled_back_task, "status", &json!("OPEN"))?;
        expect_field(&rolled_back_task, "task_version", &first_task["task_version"])?;
        fixture.verify_payable(id, false)?;

        let retried = session.request(&case.method, &endpoint, Some(&token), Some(&command), 200)?;
        expect_field(&retried, "success", &json!(true))?;
        expect_field(&retried["data"], "result_status", &json!("CONFIRMED"))?;
        let payable_id = nonempty(&retried["data"], "payable_account_id")?;
        let confirmed = fixture.detail(id)?;
        expect_field(&confirmed["statement"], "payable_account_id", &json!(payable_id))?;
        expect_field(&confirmed["statement"], "status", &json!("CONFIRMED"))?;
        expect_field(&data(session, &token, "GET", &work_path, None)?, "status", &json!("COMPLETED"))?;
        fixture.verify_payable(id, true).map_err(|error| {
            format!("injected payable write rolled back; retry confirmed the statement and completed the task but payable readback failed: {error}")
        })?;
        let payable = data(session, admin, "GET", &format!("/admin/payable-accounts/{payable_id}"), None)?;
        expect_money(&payable, "gross_total", "100.00")?;
        let [entry] = array(&payable["entries"], "exactly one settlement original entry")? else {
            return Err(format!("settlement produced more than one original entry: {payable}").into());
        };
        expect_field(entry, "entry_type", &json!("original"))?;
        return expect_money(entry, "amount", "100.00");
    }
    let response =
        session.request(&case.method, &endpoint, Some(&token), Some(&command), case.expected_status)?;
    if case.id == "TC_1493" {
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response["data"], "result_status", &json!("CONFIRMED"))?;
        expect_field(&fixture.detail(id)?["statement"], "status", &json!("CONFIRMED"))?;
        expect_field(&data(session, &token, "GET", &work_path, None)?, "status", &json!("COMPLETED"))?;
        let linked = nonempty(&response["data"], "payable_account_id")?;
        expect_field(&fixture.detail(id)?["statement"], "payable_account_id", &json!(linked))?;
        let after = data(session, admin, "GET", &format!("/admin/payable-accounts/{linked}"), None);
        let list = fixture.verify_payable(id, true);
        match (after, list) {
            (Ok(account), Ok(())) => expect_field(&account, "source_document_id", &json!(id))?,
            (Ok(account), Err(error)) => {
                return Err(format!(
                    "{error}; confirmed statement points to payable {linked}, returned detail source {}",
                    account["source_document_id"]
                )
                .into());
            },
            (Err(error), Ok(())) => return Err(error),
            (Err(detail), Err(list)) => return Err(format!(
                "confirmed statement points to payable {linked}; {list}; independent payable detail: {detail}"
            )
            .into()),
        }
        let replay =
            session.request(&case.method, &endpoint, Some(&token), Some(&command), case.expected_status)?;
        expect_field(&replay["data"], "result_status", &json!("CONFIRMED"))?;
        return fixture.verify_payable(id, true);
    }
    if case.id == "TC_1494" {
        expected_error(&response, "REQUEST_FIELD_INVALID")?;
        field_error(&response, "work_item_id")?;
    } else {
        expected_error(&response, "CONFLICT")?;
    }
    let after = fixture.detail(id)?;
    expect_field(&after["statement"], "version", &json!(version))?;
    expect_field(&after["statement"], "status", &json!("PENDING_REVIEW"))?;
    expect_field(
        &data(session, &token, "GET", &work_path, None)?,
        "task_version",
        &first_task["task_version"],
    )?;
    fixture.verify_payable(id, false)
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_3466",
        "为 TC_1488 的独立待复核单提交与 TC_1493 相同的有效确认，单据版本取当前 JSON 整数；在原始应付分录写入边界注入明确的内部错误，确保事务中止。回读单据仍 PENDING_REVIEW、待办仍开放、无应付子账或分录、无成功回执。撤除故障，原键和原载荷重试成功，只产生一笔 100.00 元应付及其原始分录",
    ),
    ("TC_1482", "success=true，返回当前单据可选的有效复核人及其必要标识"),
    ("TC_1483", "success=true，授权范围内返回指定供应商的结算单、分页及范围信息"),
    ("TC_1485", "success=true，预置可结算来源和该期间政策。返回结算草稿以及明细和差异数量"),
    ("TC_1487", "success=true，返回指定结算单详情及当前结算口径、相关明细或差异"),
    (
        "TC_1488",
        "准备锁版本 1 的可送审草稿，供应商账单身份齐全，含税试算及供应商账单均为 100.00 元，税额相同且无未决差异。制单人选另一位具备财务复核资格的人提交。回读状态 PENDING_REVIEW、版本大于 1，记录开放待办 ID、任务版本和冻结摘要。此单尚无结算应付或原始分录",
    ),
    ("TC_1489", "success=true，预置允许刷新且版本为 1 的草稿。返回刷新后单据与重新计算的明细、差异数量"),
    ("TC_1490", "success=true，预置同供应商、期间的两个凭据版本。data.source_version 为新版本"),
    (
        "TC_1492",
        "success=true，预置与结算期间政策、履约明细匹配的来源证据。data.line_count=1，返回 source_version 与 source_hash",
    ),
    (
        "TC_1493",
        "独立复核人确认 TC_1488 的待办。用送审后回读的单据版本（JSON 整数）、当前任务版本和冻结摘要提交。data.result_status=CONFIRMED，回读单据已确认、待办已完成，按此结算来源查得唯一应付子账及一条 100.00 元原始增加分录。原账号、原版本和原键原样重放返回同一结果，分录仍一条",
    ),
    (
        "TC_1494",
        "以 TC_1488 的有效送审后单据版本（JSON 整数）、任务版本及冻结摘要为前置，仅缺 work_item_id。success=false，code=REQUEST_FIELD_INVALID，fieldErrors.work_item_id 有字段提示",
    ),
    ("TC_1495", "success=true，预置版本 1 可作废单据。返回作废后的状态，原因可追溯"),
    ("TC_1496", "success=true，预置版本 1 单据及有资格的接收人。data.prepared_by 为目标账号"),
    ("TC_1497", "success=true，返回满足经办条件的有效候选账号"),
    (
        "TC_1498",
        "success=true，预置版本 1 单据及有资格的新处理人。data.difference_handler_user_id 为目标账号",
    ),
    ("TC_1499", "success=true，返回所属结算单的金额明细和分页信息"),
    ("TC_1500", "success=true，仅返回对应明细下的授权差异记录"),
    ("TC_1501", "success=true，预置可处理差异、单据及差异版本均为 1 和匹配的原因及证据。回查决议与差异状态"),
    ("TC_1502", "success=true，预置差异版本 1 与可引用材料。返回追加证据及结算差异标识"),
    (
        "TC_3338",
        "success=false，code=CONFLICT，当前锁版本匹配且草稿可刷新，但请求快照哈希对应旧来源，结算明细及差异保留",
    ),
    (
        "TC_3340",
        "success=true，以相同提交人、请求号、幂等键及账单重放，得到相同 id、source_version、source_hash，来源仅有一条",
    ),
    (
        "TC_3341",
        "success=false，code=CONFLICT，先成功记录原账单，再使用同一操作号更新 external_bill_version，原来源凭据保留",
    ),
    (
        "TC_3342",
        "制单人对 TC_1488 已送审的结算单使用回读的当前版本（JSON 整数）作废。success=false，code=BUSINESS_RULE_BLOCKED，单据仍待复核，任务仍开放",
    ),
    ("TC_3343", "success=true，经办人使用同一作废请求重放已作废草稿，结果中的锁版本与首次作废结果相同"),
    (
        "TC_3465",
        "独立准备 TC_1488 的待复核单，用新的操作号和幂等键、当前任务版本和冻结摘要，仅将单据锁版本改为送审前的 1。success=false，code=CONFLICT；单据及待办版本、状态不变，结算应付与原始分录均为零",
    ),
];
