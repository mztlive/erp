//! Authorized reads of a warehouse purchase and versioned follow-up scheduling.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::cases::commerce::fixtures::{PDF, PRODUCT_NAME, SalesFixture};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::financial_attachments::download;
use super::physical_purchase::PhysicalSourcing;
use super::purchase_fixtures::PendingPurchase;
use super::{array, data, doc_request, expected_error, nonempty, scenario};

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("purchase_order", id, contract, run)).collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(case.id.as_str(), "TC_837" | "TC_2662" | "TC_2663") {
        let fixture = session
            .setup_purchase_mail_fixture()
            .map_err(|error| format!("CSV_BLOCKED isolated purchase email recorder: {error}"))?;
        expect_field(&fixture, "enabled", &json!(true))?;
    }
    let sales = SalesFixture::new(session).map_err(|error| format!("CSV_BLOCKED sale fixture: {error}"))?;
    let sale = sales
        .create_effective("ERP-IT-PURCHASE-FOLLOW-UP", 1)
        .map_err(|error| format!("CSV_BLOCKED effective sale fixture: {error}"))?;
    let source = PhysicalSourcing::for_sale(&sales, &sale)
        .map_err(|error| format!("CSV_BLOCKED physical sourcing fixture: {error}"))?;
    let purchase = source
        .pending("erp-it-purchase-follow-up")
        .map_err(|error| format!("CSV_BLOCKED pending purchase fixture: {error}"))?;
    purchase.approve(&purchase.decision("erp-it-follow-up-purchase-approve")?)?;
    let approved = purchase.verify_approved("106.00")?;
    let vars =
        [("purchase_order_id", purchase.purchase_id.as_str()), ("asset_id", sales.evidence_id.as_str())];
    match case.id.as_str() {
        "TC_837" | "TC_2662" | "TC_2663" => purchase_mail(case, &purchase, &approved.order),
        "TC_793" => download(
            session,
            purchase.admin,
            &bind_template(&case.url, &vars)?,
            PDF,
            "application/pdf",
            "attachment",
        ),
        "TC_830" => {
            let response = doc_request(session, case, purchase.admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            let paper = &response["data"];
            let number = nonempty(&approved.order, "purchase_no")?;
            let filename = nonempty(paper, "filename")?;
            let html = nonempty(paper, "html")?;
            for expected in [number.as_str(), PRODUCT_NAME, "采购集成入库仓", "含税合计"] {
                if !html.contains(expected) {
                    return Err(format!("printed purchase is missing {expected}").into());
                }
            }
            if !filename.contains(&number) || !filename.ends_with(".html") {
                return Err(format!("unexpected purchase paper filename {filename}").into());
            }
            Ok(())
        },
        _ => schedule(case, &purchase),
    }
}

fn purchase_mail(case: &Case, purchase: &PendingPurchase<'_>, approved: &Value) -> Result<()> {
    let (session, admin, id) = (purchase.session, purchase.admin, purchase.purchase_id.as_str());
    let version = approved["version"].as_u64().ok_or("approved purchase has no integer lock version")?;
    let recipient = "original-purchase@example.test";
    let other = "changed-purchase@example.test";
    let key = "erp-it-purchase-mail-idempotency";
    let order_path = format!("/admin/purchase-orders/{id}");
    let history_path = format!("{order_path}/emails");
    let path = bind_template(&case.url, &[("purchase_order_id", id)])?;
    if data(session, admin, "GET", &history_path, None)? != json!([]) {
        return Err("new integration purchase already has an email history".into());
    }
    expect_field(&session.purchase_mail_fixture_messages()?, "messages", &json!([]))?;
    let original = json!({"expected_version":version,"recipient":recipient,"idempotency_key":key});
    let first = if case.id == "TC_837" {
        let vars = [("purchase_order_id", id), ("test_mail_address", recipient), ("idempotency_key", key)];
        let mut command: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
        command["expected_version"] = json!(version);
        data(session, admin, &case.method, &path, Some(&command))?
    } else {
        data(session, admin, "POST", &path, Some(&original))?
    };
    expect_field(&first, "status", &json!("ACCEPTED"))?;
    let message_id = nonempty(&first, "message_id")?;
    let before = session.purchase_mail_fixture_messages()?;
    let [receipt] = array(&before["messages"], "accepted messages at the loopback provider")? else {
        return Err(format!("a single purchase generated unexpected provider messages: {before}").into());
    };
    expect_field(receipt, "id", &json!(message_id))?;
    let body = &receipt["message"];
    expect_field(body, "to", &json!([recipient]))?;
    expect_field(body, "subject", &json!(format!("采购单 {}", nonempty(approved, "purchase_no")?)))?;
    let html = nonempty(body, "html")?;
    let paper = data(session, admin, "GET", &format!("{order_path}/paper"), None)?;
    expect_field(&paper, "html", &json!(html))?;
    let [attachment] = array(&body["attachments"], "original purchase HTML attachment")? else {
        return Err("the accepted purchase mail does not contain one HTML attachment".into());
    };
    expect_field(attachment, "filename", &paper["filename"])?;
    if STANDARD.decode(nonempty(attachment, "content")?)? != html.as_bytes() {
        return Err("the provider attachment did not preserve the original purchase document".into());
    }
    let history = data(session, admin, "GET", &history_path, None)?;
    let [email] = array(&history, "initial purchase mail history")? else {
        return Err(format!("expected one accepted purchase mail history row: {history}").into());
    };
    expect_field(receipt, "idempotency_key", &email["id"])?;
    expect_field(email, "recipient", &json!(recipient))?;
    expect_field(email, "status", &json!("ACCEPTED"))?;
    if case.id == "TC_837" {
        return Ok(());
    }
    let vars = [
        ("purchase_order_id", id),
        ("test_mail_address", recipient),
        ("second_test_mail_address", other),
        ("idempotency_key", key),
    ];
    let mut command: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    command["expected_version"] = json!(version);
    let response = session.request(&case.method, &path, Some(admin), Some(&command), case.expected_status)?;
    if case.id == "TC_2663" {
        expected_error(&response, "CONFLICT")?;
    } else {
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response, "data", &first)?;
    }
    expect_field(&session.purchase_mail_fixture_messages()?, "messages", &before["messages"])?;
    if data(session, admin, "GET", &history_path, None)? != history {
        return Err("repeating the purchase mail command changed the original email history".into());
    }
    Ok(())
}

fn schedule(case: &Case, purchase: &PendingPurchase<'_>) -> Result<()> {
    let session = purchase.session;
    let admin = purchase.admin;
    let path = format!("/admin/purchase-orders/{}/payment-arrangement", purchase.purchase_id);
    let initial = data(session, admin, "GET", &path, None)?;
    expect_field(&initial, "can_schedule", &json!(true))?;
    let task = nonempty(&initial, "task_id")?;
    let version = initial["task_version"].as_u64().ok_or("open follow-up lacks an integer task version")?;
    let endpoint = bind_template(&case.url, &[("purchase_order_id", &purchase.purchase_id)])?;
    let command = json!({
        "task_id":task,"expected_version":version,"follow_up_date":"2027-02-01","idempotency_key":"erp-it-purchase-follow-up-schedule",
    });
    let response = session.request("POST", &endpoint, Some(admin), Some(&command), 200)?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response, "data", &Value::Null)?;
    let saved = data(session, admin, "GET", &path, None)?;
    expect_field(&saved, "task_id", &json!(task))?;
    expect_field(&saved, "task_version", &json!(version + 1))?;
    // End of 2027-02-01 in Asia/Shanghai.
    expect_field(&saved, "follow_up_at", &json!(1_801_497_599_u64))?;
    if case.id == "TC_843" {
        return Ok(());
    }
    let mut replay = command;
    if case.id == "TC_848" {
        replay["follow_up_date"] = json!("2027-02-02");
        replay["idempotency_key"] = json!("erp-it-purchase-follow-up-stale");
    }
    let response = session.request("POST", &endpoint, Some(admin), Some(&replay), case.expected_status)?;
    if case.id == "TC_848" {
        expected_error(&response, "CONFLICT")?;
    } else {
        expect_field(&response, "success", &json!(true))?;
        expect_field(&response, "data", &Value::Null)?;
    }
    let after = data(session, admin, "GET", &path, None)?;
    expect_field(&after, "task_version", &saved["task_version"])?;
    expect_field(&after, "follow_up_at", &saved["follow_up_at"])?;
    let audits = data(
        session,
        admin,
        "GET",
        "/admin/audit-logs?action=work_item.payment_follow_up&success=true",
        None,
    )?;
    expect_field(&audits, "total", &json!(1))
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_837",
        "success=true，以具备可发送版本的采购单及已配置邮件测试接收服务执行，data 返回发送结果，邮件历史可回查收件人。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_2662",
        "邮件测试接收器已配置且首次返回 ACCEPTED。相同用户、采购单、当前确认版本、邮件收件人和幂等键重试。返回同一发件结果，测试接收器记录只增加一次",
    ),
    (
        "TC_2663",
        "邮件测试接收器已配置。先用同一操作号和另一测试收件邮箱发件成功。success=false，code=CONFLICT，测试接收器只有原收件人邮件",
    ),
    ("TC_793", "以该采购单关联销售版本上的材料执行，返回文件原始字节及附件下载头"),
    ("TC_830", "success=true，data 返回采购单号及可打印的收货与采购明细"),
    (
        "TC_843",
        "success=true，以开放付款跟进任务及当前版本执行，data=null，回查任务已安排所填日期。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_848",
        "付款跟进任务样本的当前版本为 2。success=false，code=CONFLICT，提示刷新后重新安排，日期保持原值",
    ),
    (
        "TC_2659",
        "以同一任务负责人首次设置日期后原样重发。success=true、data=null，任务跟进日期和版本均保留首次提交后的值，成功审计仅一条",
    ),
];
