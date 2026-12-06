use std::sync::Barrier;
use std::thread;

use serde_json::{Value, json};

use crate::cases::commerce::fixtures::SalesFixture;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::receipt_fixtures::{RECEIPTS, ReceiptFixture};
use super::{array, data, doc_request, expected_error, nonempty, publish_single_node_approval, scenario};

const NUMBER: &str = "ERP-IT-RECEIPT-FLOW";
const COMMIT_KEY: &str = "erp-it-receipt-flow-commit";
const WITHDRAW_KEY: &str = "erp-it-receipt-flow-withdraw";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("receivable", id, contract, receipt_flow)).collect()
}

fn receipt_flow(case: &Case, session: &TestSession) -> Result<()> {
    let sale = SalesFixture::new(session)
        .and_then(|fixture| {
            fixture.create_effective("ERP-IT-RECEIPT-FLOW-SALE", if is_competition(case) { 5 } else { 6 })
        })
        .map_err(|error| format!("CSV_BLOCKED could not prepare the effective sale: {error}"))?;
    let admin = session.login_admin()?;
    if case.id == "TC_2733" {
        return reject_self_approval(case, session, &admin, &sale);
    }
    let receipt = ReceiptFixture::for_sale(session, &admin, &sale)
        .map_err(|error| format!("CSV_BLOCKED could not prepare the receipt fixture: {error}"))?;
    let vars = [
        ("sales_order_id", receipt.sales_id.as_str()),
        ("receivable_account_id", receipt.account_id.as_str()),
        ("receivable_entry_id", receipt.entry_id.as_str()),
        ("party_id", receipt.party_id.as_str()),
        ("customer_id", receipt.customer_id.as_str()),
        ("receipt_no", NUMBER),
        ("idempotency_key", COMMIT_KEY),
        ("different_receipt_no", "ERP-IT-OTHER-RECEIPT"),
    ];
    if is_competition(case) {
        return competition(case, &receipt, &vars);
    }
    match case.id.as_str() {
        "TC_888" | "TC_945" => {
            let result = doc_request(session, case, &admin, &vars)?;
            expect_field(&result, "success", &json!(true))?;
            let source = &result["data"];
            expect_field(source, "sales_order_id", &json!(receipt.sales_id))?;
            expect_field(source, "receivable_account_id", &json!(receipt.account_id))?;
            if case.id == "TC_888" {
                expect_field(source, "receivable_entry_id", &json!(receipt.entry_id))?;
            }
            return Ok(());
        },
        "TC_889" => {
            let result = doc_request(session, case, &admin, &vars)?;
            expect_field(&result, "success", &json!(true))?;
            let page = &result["data"];
            expect_field(page, "total", &json!(1))?;
            nonempty(page, "scope_version")?;
            if !page["summary"].is_object() {
                return Err(format!("missing receivable summary: {page}").into());
            }
            let [row] = array(&page["items"], "filtered receivable accounts")? else {
                return Err(format!("receivable page did not return one row: {page}").into());
            };
            expect_field(row, "id", &json!(receipt.account_id))?;
            return expect_field(row, "sales_order_id", &json!(receipt.sales_id));
        },
        "TC_893" => {
            let result = doc_request(session, case, &admin, &vars)?;
            expect_field(&result, "success", &json!(true))?;
            expect_field(&result["data"], "id", &json!(receipt.account_id))?;
            expect_field(&result["data"], "gross_total", &json!("120.00"))?;
            return verify_balances(&result["data"], "0.00", "120.00", "0.00", "120.00");
        },
        "TC_894" | "TC_2737" | "TC_2738" => {
            let posted = receipt
                .posted(NUMBER, "106.00", COMMIT_KEY)
                .map_err(|error| format!("CSV_BLOCKED could not post fixture receipt: {error}"))?;
            let id = nonempty(&posted, "id")?;
            if case.id == "TC_894" {
                let result = doc_request(session, case, &admin, &vars)?;
                expect_field(&result, "success", &json!(true))?;
                expect_field(&result["data"], "total", &json!(1))?;
                nonempty(&result["data"], "scope_version")?;
                let [row] = array(&result["data"]["items"], "filtered receipts")? else {
                    return Err(format!("expected posted receipt in filtered page: {result}").into());
                };
                return expect_field(row, "id", &json!(id));
            }
            let vars = [("customer_receipt_id", id.as_str())];
            if case.id == "TC_2737" {
                let result = doc_request(session, case, &admin, &vars)?;
                expect_field(&result, "success", &json!(true))?;
                expect_field(&result["data"], "id", &json!(id))?;
                expect_field(&result["data"], "version", &posted["version"])?;
                expect_field(&result["data"], "amount", &json!("106.00"))?;
                return expect_field(&result["data"], "status", &json!("posted"));
            }
            let result = request_with_version(case, &receipt, &vars, "version", &posted["version"])?;
            expected_error(&result, "CONFLICT")?;
            let after = receipt.receipt(&id)?;
            expect_field(&after, "amount", &posted["amount"])?;
            if after.get("bank_reference") != posted.get("bank_reference") {
                return Err(format!("posted receipt bank reference changed: {after}").into());
            }
            return Ok(());
        },
        "TC_899" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "status", &json!("draft"))?;
            let id = nonempty(&response["data"], "id")?;
            let read = data(session, &admin, "GET", &format!("{RECEIPTS}/{id}/draft"), None)?;
            expect_field(&read, "status", &json!("draft"))?;
            return expect_field(&read, "pending_allocations", &receipt.allocations("106.00"));
        },
        _ => {},
    }

    let initial = match case.id.as_str() {
        "TC_901" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
        "TC_903" => {
            let draft =
                data(session, &admin, "POST", RECEIPTS, Some(&receipt.receipt_fields(NUMBER, "106.00")))?;
            let mut vars = vars.to_vec();
            let id = nonempty(&draft, "id")?;
            vars.push(("customer_receipt_id", &id));
            let response =
                request_with_version(case, &receipt, &vars, "expected_version", &draft["version"])?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(id))?;
            response["data"].clone()
        },
        _ => receipt.commit(NUMBER, "106.00", COMMIT_KEY)?,
    };
    expect_field(&initial, "status", &json!("IN_APPROVAL"))?;
    let id = nonempty(&initial, "id")?;
    let task = receipt.task(&id)?;
    let before = receipt.receivable()?;
    verify_balances(&before, "0.00", "120.00", "106.00", "14.00")?;
    match case.id.as_str() {
        "TC_901" | "TC_903" => Ok(()),
        "TC_905" | "TC_2736" => {
            let vars = [("customer_receipt_id", id.as_str()), ("idempotency_key", WITHDRAW_KEY)];
            let response =
                request_with_version(case, &receipt, &vars, "expected_version", &initial["version"])?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(id))?;
            let after = receipt.receipt(&id)?;
            expect_field(&after, "status", &json!("draft"))?;
            verify_balances(&receipt.receivable()?, "0.00", "120.00", "0.00", "120.00")?;
            let audit_path = "/admin/audit-logs?action=customer_receipt.cancel_approval&success=true";
            if case.id == "TC_2736" {
                let first_audit = data(session, &admin, "GET", audit_path, None)?;
                expect_field(&first_audit, "total", &json!(1))?;
                let response =
                    request_with_version(case, &receipt, &vars, "expected_version", &initial["version"])?;
                expect_field(&response, "success", &json!(true))?;
                expect_field(&response["data"], "id", &json!(id))?;
                expect_field(&receipt.receipt(&id)?, "version", &after["version"])?;
                expect_field(&data(session, &admin, "GET", audit_path, None)?, "total", &json!(1))?;
            }
            verify_task_closed(&receipt, &task)
        },
        "TC_2734" | "TC_2735" => {
            let response = doc_request(session, case, &admin, &vars)?;
            if case.id == "TC_2734" {
                expect_field(&response, "success", &json!(true))?;
                expect_field(&response["data"], "id", &json!(id))?;
            } else {
                expected_error(&response, "CONFLICT")?;
            }
            let page = data(session, &admin, "GET", RECEIPTS, None)?;
            expect_field(&page, "total", &json!(1))?;
            expect_field(&receipt.task(&id)?, "id", &task["id"])?;
            verify_balances(&receipt.receivable()?, "0.00", "120.00", "106.00", "14.00")
        },
        _ => Err(format!("unrecognized receipt flow case {}", case.id).into()),
    }
}

fn reject_self_approval(case: &Case, session: &TestSession, admin: &str, sale: &Value) -> Result<()> {
    let id = nonempty(sale, "id")?;
    let profile = data(session, admin, "GET", "/account/profile", None)?;
    let admin_id = nonempty(&profile, "userid")?;
    publish_single_node_approval(session, admin, "customer_receipt", &admin_id)?;
    let page = data(session, admin, "GET", &format!("/admin/receivable-accounts?sales_order_id={id}"), None)?;
    let account_id = nonempty(&page["items"][0], "id")?;
    let account_path = format!("/admin/receivable-accounts/{account_id}");
    let initial = data(session, admin, "GET", &account_path, None)?;
    let party = nonempty(&initial, "counterparty_party_id")?;
    let customer = nonempty(&initial, "customer_id")?;
    let entry = nonempty(&initial["entries"][0], "id")?;
    let response = doc_request(
        session,
        case,
        admin,
        &[
            ("party_id", &party),
            ("customer_id", &customer),
            ("receivable_entry_id", &entry),
            ("receipt_no", NUMBER),
            ("idempotency_key", COMMIT_KEY),
        ],
    )?;
    expected_error(&response, "INVALID_REQUEST")?;
    let message = nonempty(&response, "errorMessage")?;
    if !message.contains("审批") || !message.contains("提交人") {
        return Err(format!("self-approval conflict is not identified: {message}").into());
    }
    let receipts = data(session, admin, "GET", &format!("{RECEIPTS}?sales_order_id={id}"), None)?;
    expect_field(&receipts, "total", &json!(0))?;
    let after = data(session, admin, "GET", &account_path, None)?;
    for field in ["settled_total", "open_total", "entries", "allocations"] {
        if after.get(field) != initial.get(field) {
            return Err(format!("self-approval changed receivable {field}").into());
        }
    }
    Ok(())
}

fn competition(case: &Case, receipt: &ReceiptFixture<'_>, vars: &[(&str, &str)]) -> Result<()> {
    verify_balances(&receipt.receivable()?, "0.00", "100.00", "0.00", "100.00")?;
    let authorization = format!("Bearer {}", receipt.admin);
    let barrier = Barrier::new(2);
    let payloads = ["a", "b"].map(|suffix| {
        receipt.commit_command(&format!("{NUMBER}-{suffix}"), "60.00", &format!("{COMMIT_KEY}-{suffix}"))
    });
    let bodies = thread::scope(|scope| {
        let barrier = &barrier;
        let authorization = authorization.as_str();
        let handles = payloads.map(|payload| {
            scope.spawn(move || {
                let payload = serde_json::to_vec(&payload)?;
                barrier.wait();
                receipt.session.send(
                    "POST",
                    &format!("{RECEIPTS}/commit"),
                    &[("authorization", authorization), ("content-type", "application/json")],
                    Some(&payload),
                )
            })
        });
        let [first, second] = handles;
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>([
            first.join().map_err(|_| "first competing receipt thread panicked")??,
            second.join().map_err(|_| "second competing receipt thread panicked")??,
        ])
    })?;
    let (winner, loser) = match [bodies[0].status, bodies[1].status] {
        [200, 409] => (&bodies[0], &bodies[1]),
        [409, 200] => (&bodies[1], &bodies[0]),
        status => {
            return Err(
                format!("expected one 200 and one 409 from competing submissions, got {status:?}").into()
            );
        },
    };
    let winning_body = winner.json()?;
    let losing_body = loser.json()?;
    expected_error(&losing_body, "CONFLICT")?;
    expect_field(&winning_body, "success", &json!(true))?;
    let initial = &winning_body["data"];
    let id = nonempty(initial, "id")?;
    let task = receipt.task(&id)?;
    let receipts = data(receipt.session, receipt.admin, "GET", RECEIPTS, None)?;
    expect_field(&receipts, "total", &json!(1))?;
    expect_field(&receipts["items"][0], "id", &json!(id))?;
    if case.id == "TC_3436" {
        let response = doc_request(receipt.session, case, receipt.admin, vars)?;
        expect_field(&response, "success", &json!(true))?;
        return verify_balances(&response["data"], "0.00", "100.00", "60.00", "40.00");
    }

    verify_balances(&receipt.receivable()?, "0.00", "100.00", "60.00", "40.00")?;
    let current = receipt.receipt(&id)?;
    if case.id == "TC_3437" {
        let response = request_with_version(
            case,
            receipt,
            &[("customer_receipt_id", &id), ("idempotency_key", WITHDRAW_KEY)],
            "expected_version",
            &current["version"],
        )?;
        expect_field(&response, "success", &json!(true))?;
        expect_field(&receipt.receipt(&id)?, "status", &json!("draft"))?;
        verify_task_closed(receipt, &task)?;
        return verify_balances(&receipt.receivable()?, "0.00", "100.00", "0.00", "100.00");
    }

    let task_id = nonempty(&task, "id")?;
    let version = nonempty(&task, "task_version")?;
    let response = doc_request(
        receipt.session,
        case,
        &receipt.approver,
        &[
            ("approval_work_item_id", &task_id),
            ("task_version", &version),
            ("request_key", "erp-it-receipt-final"),
        ],
    )?;
    expect_field(&response, "success", &json!(true))?;
    let read = receipt.receipt(&id)?;
    if case.id == "TC_3438" {
        expect_field(&read, "status", &json!("posted"))?;
        let [allocation] = array(&read["allocations"], "final receipt allocations")? else {
            return Err(format!("expected one final allocation: {read}").into());
        };
        expect_field(allocation, "receivable_entry_id", &json!(receipt.entry_id))?;
        expect_field(allocation, "allocated_amount", &json!("60.00"))?;
        verify_balances(&receipt.receivable()?, "60.00", "40.00", "0.00", "40.00")
    } else {
        expect_field(&read, "status", &json!("REJECTED"))?;
        expect_field(&read, "allocations", &json!([]))?;
        verify_balances(&receipt.receivable()?, "0.00", "100.00", "0.00", "100.00")
    }
}

fn verify_balances(ledger: &Value, settled: &str, open: &str, reserved: &str, available: &str) -> Result<()> {
    expect_field(ledger, "settled_total", &json!(settled))?;
    expect_field(ledger, "open_total", &json!(open))?;
    let [entry] = array(&ledger["entries"], "receivable entries")? else {
        return Err(format!("expected a unique receivable entry: {ledger}").into());
    };
    expect_field(entry, "receipt_reserved", &json!(reserved))?;
    expect_field(entry, "receipt_available", &json!(available))
}

fn request_with_version(
    case: &Case,
    fixture: &ReceiptFixture<'_>,
    vars: &[(&str, &str)],
    key: &str,
    version: &Value,
) -> Result<Value> {
    let path = bind_template(&case.url, vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, vars)?)?;
    payload[key] = version.clone();
    fixture.session.request(&case.method, &path, Some(fixture.admin), Some(&payload), case.expected_status)
}

fn is_competition(case: &Case) -> bool {
    matches!(case.id.as_str(), "TC_3436" | "TC_3437" | "TC_3438" | "TC_3439")
}

fn verify_task_closed(receipt: &ReceiptFixture<'_>, task: &Value) -> Result<()> {
    let path = format!("/admin/work-items/{}", nonempty(task, "id")?);
    let read = data(receipt.session, receipt.admin, "GET", &path, None)?;
    expect_field(&read, "status", &json!("CLOSED"))
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_2733",
        "当前财务账号具备提交资格，但在已发布流程中解析为本单审批人。以合法回款和核销分配执行。success=false，code=INVALID_REQUEST，提示提交人不得审批自己的单据，回款与核销不写入",
    ),
    ("TC_888", "success=true，以可见应收分录执行，data 标明该应收分录及归属销售单"),
    ("TC_889", "success=true，data.items 只含该销售单的可见应收子账，返回 total、summary 和 scope_version"),
    ("TC_893", "success=true，data 返回指定子账与可见金额"),
    ("TC_894", "success=true，data.items 只含所选销售单的可见回款，返回 total 和 scope_version"),
    ("TC_899", "success=true，data 返回回款草稿，详情草稿接口可读回待核销分配"),
    ("TC_901", "success=true，以分配足额且有提交权限的经办人执行，data 返回递交后的回款，生成审批任务"),
    (
        "TC_903",
        "success=true，以待提交回款和当前版本执行，data 返回同一回款及审批状态。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_905",
        "success=true，以可撤回的审批中回款和当前版本执行，data 返回同一回款，回查审批已撤回。数值版本取对应测试数据的当前值",
    ),
    ("TC_945", "success=true，data 标明指定应收子账及关联销售单"),
    (
        "TC_2734",
        "原提交人和权限保持，第一次成功后原样重发。不重复新增回款或冻结分配，data 回款 ID 与第一次一致，审批实例数不增加",
    ),
    (
        "TC_2735",
        "以原提交人先用相同操作号和不同回款单号完成首次提交。success=false，code=CONFLICT，没有第二回款或第二审批实例",
    ),
    (
        "TC_2736",
        "保留原撤回人的当前权限。已成功撤回后，以原版本、撤回原因及幂等键再次请求。data 回读同一回款及当前状态，关闭审批任务和撤回审计均只发生一次",
    ),
    (
        "TC_2737",
        "由仍具备原回款提交权限和完整来源资格的登记人执行。success=true，data.status=posted，可查当前金额及版本，成功响应用于确认已经提交的结果",
    ),
    (
        "TC_2738",
        "以回款登记人和当前版本执行，原回款已过账。success=false，code=CONFLICT，回款金额和银行流水参考保持原值",
    ),
    (
        "TC_3436",
        "使用同一主体、同一应收子账和唯一原始分录，未收 100.00，无冲减及占用。启用有独立末审人的回款流程，在并发屏障后同时发送两份 TC_2734 的合法提交；单号、幂等键各异，每份到账和核销均为 60.00。两次响应按状态计数必须为一笔 200、一笔 409（可核销余额不足），不指定赢家。两命令均结束后用有完整范围的账号读取本详情：settled_total=0.00，目标分录 receipt_reserved=60.00、receipt_available=40.00；按两单号回查，只有赢家生成审批中回款和审批实例。",
    ),
    (
        "TC_3437",
        "独立运行 TC_3436 后，原登记人用赢家的回款 ID 和刚回读的整数版本替换 expected_version 样例值，首次撤回。回查原回款为 draft、审批已撤回；应收详情 settled_total=0.00，原分录 receipt_reserved=0.00、receipt_available=100.00，无正式核销。",
    ),
    (
        "TC_3438",
        "独立运行 TC_3436 并保留赢家的 60.00 占用，选其最后一个开放审批任务。由指定审批人用当前任务版本批准。回查原回款为 posted、对该分录仅一笔正式核销 60.00；应收详情 settled_total=60.00、open_total=40.00，分录 receipt_reserved=0.00、receipt_available=40.00。",
    ),
    (
        "TC_3439",
        "独立运行 TC_3436 后，由指定审批人用赢家回款的当前开放任务和版本驳回。回查回款为 REJECTED，本轮审批结束；应收详情 settled_total=0.00，原分录 receipt_reserved=0.00、receipt_available=100.00，无正式核销。",
    ),
];
