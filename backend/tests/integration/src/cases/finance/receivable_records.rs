use serde_json::{Value, json};

use crate::cases::commerce::fixtures::SalesFixture;
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, RegisteredCase, expect_field};

use super::{
    account_id, array, assign_home_department, create_supplier, data, doc_request, expect_money,
    expected_error, field_error, nonempty, provision_account, publish_single_node_approval, scenario,
};

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("receivable", id, contract, receivable)).collect()
}

fn receivable(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_891" {
        return create_first_receivable(case, session);
    }
    let admin = session.login_admin()?;
    let user = account_id(session, &admin, "admin")?;
    assign_home_department(session, &admin, &user)?;
    let customer = data(
        session,
        &admin,
        "POST",
        "/admin/customer-profiles",
        Some(&json!({
            "idempotency_key":"erp-it-receivable-customer", "legal_name":"应收集成测试客户",
            "default_payment_term_id":"POSTPAY_NET15", "effective_from":"2024-01-01",
            "change_reason":"财务集成测试客户夹具",
        })),
    )?;
    let customer_id = nonempty(&customer, "customer_id")?;
    let party = nonempty(&customer, "party_id")?;
    let vars = [
        ("customer_id", customer_id.as_str()),
        ("party_id", party.as_str()),
        ("receipt_no", "ERP-IT-RECEIPT"),
        ("invoice_no", "20261120000012345678"),
        ("sales_order_id", ABSENT_FIXTURE_ID),
        ("sales_order_revision_id", ABSENT_FIXTURE_ID),
        ("invoice_work_item_id", ABSENT_FIXTURE_ID),
        ("task_version", "1"),
        ("idempotency_key", "erp-it-receivable-request"),
    ];
    match case.id.as_str() {
        "TC_907" | "TC_896" | "TC_898" | "TC_933" | "TC_935" | "TC_2732" => {
            receipt_case(case, session, &admin, &customer_id, &party, &vars)
        },
        "TC_947" | "TC_948" | "TC_949" => {
            let response = doc_request(session, case, &admin, &vars)?;
            expected_error(&response, "INVALID_REQUEST")?;
            field_error(&response, if case.id == "TC_947" { "account_seq" } else { "allocations" })?;
            for path in [
                "/admin/receivable-accounts",
                "/admin/customer-receipts",
                "/admin/invoices",
                "/admin/work-items?scope=mine&work_item_type=DOCUMENT_APPROVAL",
            ] {
                let page = data(session, &admin, "GET", path, None)?;
                expect_field(&page, "items", &json!([]))?;
            }
            Ok(())
        },
        _ => invoice_case(case, session, &admin, &party, &vars),
    }
}

fn create_first_receivable(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let admin = &sales.base.token;
    let mut draft = sales.editable_draft(1);
    draft["lines"][0]["goods"]["unit_price_gross"] = json!("106.00");
    let order = sales.create_effective_with_draft("ERP-IT-AR-UNACCOUNTED", &draft)?;
    let id = nonempty(&order, "id")?;
    let revision = nonempty(&order, "current_revision_id")?;
    let account_query = format!("/admin/receivable-accounts?sales_order_id={id}");
    let initially = data(session, admin, "GET", &account_query, None)?;
    expect_field(&initially, "total", &json!(1))?;
    let history = session
        .finance_scenario(json!({
            "operation":"unaccounted_sales_revision","sales_order_id":id,"revision_id":revision,
        }))
        .map_err(|error| {
            format!("CSV_BLOCKED effective sales revision awaiting initial accounting: {error}")
        })?;
    expect_field(&history, "sales_order_id", &json!(id))?;
    expect_field(&history, "revision_id", &json!(revision))?;
    expect_field(&history, "customer_id", &json!(sales.base.customer_id))?;
    expect_field(&history, "previous_account_id", &initially["items"][0]["id"])?;
    expect_field(&data(session, admin, "GET", &account_query, None)?, "total", &json!(0))?;
    let source = sales.order(&id)?;
    expect_field(&source, "current_revision_id", &json!(revision))?;
    expect_field(&source, "commercial_status", &json!("EFFECTIVE"))?;
    let party_id = nonempty(&history, "counterparty_party_id")?;
    let response = doc_request(
        session,
        case,
        admin,
        &[
            ("sales_order_id", &id),
            ("sales_order_revision_id", &revision),
            ("customer_id", &sales.base.customer_id),
            ("party_id", &party_id),
        ],
    )?;
    expect_field(&response, "success", &json!(true))?;
    let account = &response["data"];
    let account_id = nonempty(account, "id")?;
    if history["previous_account_id"] == account_id {
        return Err("initial posting reused the detached historical account identity".into());
    }
    expect_field(account, "source_sales_order_revision_id", &json!(revision))?;
    expect_money(account, "gross_total", "106.00")?;
    let after = data(session, admin, "GET", &account_query, None)?;
    expect_field(&after, "total", &json!(1))?;
    expect_field(&after["items"][0], "id", &json!(account_id))?;
    let detail = data(session, admin, "GET", &format!("/admin/receivable-accounts/{account_id}"), None)?;
    expect_field(&detail, "sales_order_id", &json!(id))?;
    expect_field(&detail, "account_seq", &json!(1))?;
    expect_field(&detail, "counterparty_party_id", &json!(party_id))?;
    expect_money(&detail, "open_total", "106.00")?;
    let [entry] = array(&detail["entries"], "initial receivable entries")? else {
        return Err(format!("expected exactly one original receivable entry: {detail}").into());
    };
    expect_field(entry, "entry_type", &json!("original"))?;
    expect_field(entry, "direction", &json!("increase"))?;
    expect_field(entry, "source_document_id", &json!(id))?;
    expect_field(entry, "source_sequence", &json!(1))?;
    expect_field(entry, "due_date", &json!("2027-02-01"))?;
    expect_money(entry, "amount", "106.00")
}

fn receipt_case(
    case: &Case,
    session: &TestSession,
    admin: &str,
    customer: &str,
    party: &str,
    vars: &[(&str, &str)],
) -> Result<()> {
    if case.id == "TC_2732" {
        provision_account(
            session,
            admin,
            "finance-receipt-viewer",
            &["customer_receipt:list", "customer_receipt:detail"],
        )?;
        let reader = session.login("finance-receipt-viewer", session.admin_password())?;
        let response = doc_request(session, case, &reader, vars)?;
        expected_error(&response, "PERMISSION_DENIED")?;
        return expect_field(
            &data(session, admin, "GET", "/admin/customer-receipts", None)?,
            "total",
            &json!(0),
        );
    }
    publish_receipt_approval(session, admin)
        .map_err(|error| format!("CSV_BLOCKED could not publish the receipt approval fixture: {error}"))?;
    let original = if case.id == "TC_896" {
        let response = doc_request(session, case, admin, vars)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(
            session,
            admin,
            "POST",
            "/admin/customer-receipts",
            Some(&json!({
                "receipt_no":"ERP-IT-RECEIPT", "counterparty_party_id":party, "customer_id":customer,
                "received_at":1795132800_u64, "amount":"106.00",
            })),
        )?
    };
    let id = nonempty(&original, "id")?;
    let path = format!("/admin/customer-receipts/{id}");
    let version = &original["version"];
    let mut vars = vars.to_vec();
    vars.extend([("customer_receipt_id", id.as_str()), ("receivable_entry_id", ABSENT_FIXTURE_ID)]);
    let read = match case.id.as_str() {
        "TC_898" | "TC_935" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            response["data"].clone()
        },
        "TC_907" => {
            let response = doc_request(session, case, admin, &vars)?;
            expected_error(&response, "CONFLICT")?;
            if !nonempty(&response, "errorMessage")?.contains("自动过账") {
                return Err(
                    format!("response did not explain automatic posting after approval: {response}").into()
                );
            }
            data(session, admin, "GET", &path, None)?
        },
        "TC_933" => {
            expect_field(&original, "version", &json!(1))?;
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "bank_reference", &json!("BANK-TEST-0001"))?;
            let read = data(session, admin, "GET", &path, None)?;
            expect_field(&read, "version", &json!(2))?;
            expect_field(&read, "bank_reference", &json!("BANK-TEST-0001"))?;
            read
        },
        _ => data(session, admin, "GET", &path, None)?,
    };
    expect_field(&read, "id", &json!(id))?;
    expect_field(&read, "status", &json!("draft"))?;
    expect_field(&read, "amount", &json!("106.00"))?;
    if case.id == "TC_935" {
        expect_field(&read, "pending_allocations", &json!([]))
    } else {
        if case.id != "TC_933" {
            expect_field(&read, "version", version)?;
        }
        expect_field(&read, "allocations", &json!([]))
    }
}

fn publish_receipt_approval(session: &TestSession, admin: &str) -> Result<()> {
    let approver = provision_account(
        session,
        admin,
        "finance-receipt-approver",
        &["approval_instance:read", "approval_instance:decide", "receivable_account:detail"],
    )?;
    publish_single_node_approval(session, admin, "customer_receipt", &approver)
}

fn invoice_case(
    case: &Case,
    session: &TestSession,
    admin: &str,
    party: &str,
    vars: &[(&str, &str)],
) -> Result<()> {
    let path = "/admin/invoices";
    if case.id == "TC_2743" {
        let response = doc_request(session, case, admin, vars)?;
        expected_error(&response, "BUSINESS_RULE_BLOCKED")?;
        let invoices = data(session, admin, "GET", &format!("{path}?invoice_no=20261120000012345678"), None)?;
        return expect_field(&invoices, "total", &json!(0));
    }
    let invoice = if case.id == "TC_911" {
        let response = doc_request(session, case, admin, vars)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        create_invoice(session, admin, "sales", party, "20261120000012345678")?
    };
    let id = nonempty(&invoice, "id")?;
    let mut vars = vars.to_vec();
    vars.push(("invoice_id", &id));
    if case.id == "TC_909" {
        let supplier = create_supplier(session, admin, "invoice-counterparty")?;
        let supplier = data(session, admin, "GET", &format!("/admin/suppliers/{supplier}"), None)?;
        let supplier_party = supplier["supplier"]["party_id"]
            .as_str()
            .or_else(|| supplier["party_id"].as_str())
            .ok_or_else(|| format!("missing supplier party in {supplier}"))?;
        create_invoice(session, admin, "purchase", supplier_party, "20261120000012345679")?;
        let response = doc_request(session, case, admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        let page = &response["data"];
        expect_field(page, "total", &json!(1))?;
        nonempty(page, "scope_version")?;
        let items = array(&page["items"], "sales invoices")?;
        let [item] = items else {
            return Err(format!("expected exactly one sales invoice, got {items:?}").into());
        };
        expect_field(item, "id", &json!(id))?;
        return expect_field(item, "invoice_direction", &json!("sales"));
    }
    let detail = if case.id == "TC_913" {
        let response = doc_request(session, case, admin, &vars)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(session, admin, "GET", &format!("{path}/{id}"), None)?
    };
    expect_field(&detail, "id", &json!(id))?;
    expect_field(&detail, "party_id", &json!(party))?;
    expect_field(&detail, "gross_amount", &json!("106.00"))?;
    expect_field(&detail, "net_amount", &json!("100.00"))?;
    expect_field(&detail, "tax_amount", &json!("6.00"))?;
    expect_field(&detail, "allocations", &json!([]))
}

fn create_invoice(
    session: &TestSession,
    admin: &str,
    direction: &str,
    party: &str,
    no: &str,
) -> Result<Value> {
    data(
        session,
        admin,
        "POST",
        "/admin/invoices",
        Some(&json!({
            "invoice_direction":direction, "invoice_kind":"blue", "party_id":party, "invoice_no":no, "invoice_date":"2026-11-20",
            "gross_amount":"106.00", "net_amount":"100.00", "tax_amount":"6.00",
        })),
    )
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_891", "success=true，以尚可创建对应序号子账的销售版本执行，data 返回子账金额，回查对应应收分录"),
    ("TC_896", "success=true，以有回款登记权限及有效往来主体执行，data 返回新建回款及金额，回查状态为 draft"),
    ("TC_898", "success=true，data 返回指定回款与其可见核销记录"),
    ("TC_907", "code=CONFLICT，errorMessage 提示客户回款须在审批最终通过后自动过账，无新增核销"),
    ("TC_909", "success=true，data.items 仅含可见销项发票，返回分页总数及范围版本"),
    ("TC_911", "success=true，以有效抬头主体和未登记票号执行，data 返回发票，票面金额等于净额加税额"),
    ("TC_913", "success=true，data 返回指定发票及可见的分摊信息"),
    (
        "TC_933",
        "success=true，以当前版本草稿执行，data 返回更新后的银行流水参考或金额。数值版本取对应测试数据的当前值",
    ),
    ("TC_935", "success=true，以有编辑权限的回款草稿执行，data 包含可编辑回款与待核销分配"),
    ("TC_947", "success=false，code=INVALID_REQUEST，fieldErrors.account_seq 带子账序号错误"),
    (
        "TC_948",
        "success=false，code=INVALID_REQUEST，fieldErrors.allocations 提示至少提供一条核销分配，无审批任务",
    ),
    ("TC_949", "success=false，code=INVALID_REQUEST，fieldErrors.allocations 提示至少提供一条发票分配"),
    (
        "TC_2732",
        "测试角色有财务查阅权限但缺回款创建权限，使用有效的客户、往来主体及金额。success=false，code=PERMISSION_DENIED，回款明细与余额保持原值",
    ),
    (
        "TC_2743",
        "含税 106.00，净额 100.00 和税额 5.99，未提供合法尾差。success=false，code=BUSINESS_RULE_BLOCKED，不登记票号或附件",
    ),
];
