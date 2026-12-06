use super::exports;
use super::transfers::{DATA_TRANSFER_TRIALS, create_transfer};
use super::*;
use crate::cases::commerce::fixtures::{PDF, SALES_PATH, SalesFixture};

const COPIES: &str = "/account/approval-copies";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let root = &sales.base.token;
    let copy = case.module == "approval_copies";
    let download_only = matches!(case.id.as_str(), "TC_090" | "TC_112");
    let approver_token = sales.configure_approval()?;
    let recipient_token = if copy {
        let (recipient, _) =
            provision(session, root, "it-frozen-material-recipient", TEST_PASSWORD, &[], &[])?;
        let profile = get_data(session, approver_token, "/account/profile")?;
        let approval = definitions::draft(session, root, "sales_order", "it-copy-sales-evidence-graph")?;
        let configured = definitions::save_nodes(
            session,
            root,
            &approval,
            "it-copy-sales-evidence-nodes",
            json!([definitions::node("销售凭证核对", 1, text(&profile, "userid")?)]),
            Some(json!([{"trigger":"STARTED", "recipient_user_ids":[recipient]}])),
        )?;
        definitions::publish(session, root, &configured, "it-copy-sales-evidence-publish")?;
        Some(session.login("it-frozen-material-recipient", TEST_PASSWORD)?)
    } else {
        None
    };
    let draft = sales.create_draft("IT-APPROVED-FROZEN-FILED-SALE", 2)?;
    let order_id = text(&draft, "id")?;
    let file = if download_only { attach_other_file(&sales, order_id)? } else { sales.evidence_id.clone() };
    let version = match draft["version"].as_u64() {
        Some(version) => version,
        None => text(&draft, "version")?.parse::<u64>()?,
    };
    sales.base.request("POST", &format!("{SALES_PATH}/{order_id}/submit"), Some(&json!({
        "version":version, "idempotency_key":"it-frozen-material-sale-submit", "draft":sales.editable_draft(2),
        "customer_id":sales.base.customer_id,
    })))?;
    sales.base.drain_resource_grants()?;
    let started =
        get_data(session, root, "/admin/approval-instances?view=started&document_type=sales_order&limit=10")?;
    let instance = find(array(&started, "items")?, "document_id", order_id)?;
    let instance_id = text(instance, "instance_id")?;
    let mut receipt = String::new();
    if let Some(recipient) = recipient_token.as_ref() {
        let inbox = get_data(session, recipient, COPIES)?;
        let row = find(array(&inbox, "items")?, "instance_id", instance_id)?;
        receipt = text(row, "id")?.to_owned();
        let frozen = get_data(session, recipient, &format!("{COPIES}/{receipt}"))?;
        ensure(
            frozen["materials"].to_string().contains(&file),
            "approval copy's real frozen materials omit the attached file",
        )?;
    }
    let token = recipient_token.as_deref().unwrap_or(approver_token);
    let vars = [
        ("copy_receipt_id", receipt.as_str()),
        ("copy_file_id", file.as_str()),
        ("instance_id", instance_id),
        ("file_asset_id", file.as_str()),
    ];
    let path = bind_template(&case.url, &vars)?;
    let authorization = format!("Bearer {token}");
    if case.id == "TC_1729" {
        let previous = get_data(session, root, &format!("/admin/file-assets/{file}"))?;
        let current = session.request(
            "PUT",
            &format!("/admin/file-assets/{file}/scan-result"),
            Some(root),
            Some(&json!({
                "version":previous["version"], "security_scan_status":"passed",
            })),
            200,
        )?;
        ok(&current)?;
        ensure(
            current["data"]["version"] != previous["version"],
            "genuine scan update did not increment frozen asset's version",
        )?;
    }
    if case.id == "TC_1730" {
        let available = session.send("GET", &path, &[("Authorization", &authorization)], None)?;
        available.expect_status("GET", &path, 200)?;
        ensure(available.body == PDF, "eligible frozen reference did not initially deliver the PDF")?;
        let asset_path = format!("/admin/file-assets/{file}");
        let before = get_data(session, root, &asset_path)?;
        session.change_approval_history_fixture(
            "quarantine_owned_frozen_asset",
            &file,
            &sales.base.account,
        )?;
        let current = get_data(session, root, &asset_path)?;
        expect_field(&current, "version", &before["version"])?;
        expect_field(&current, "content_hmac", &before["content_hmac"])?;
        expect_field(&current, "security_scan_status", &json!("quarantined"))?;
    }
    if case.id == "TC_1714" {
        let available = session.send("GET", &path, &[("Authorization", &authorization)], None)?;
        available.expect_status("GET", &path, 200)?;
        ensure(
            available.body == PDF,
            "download did not reach the original PDF before the scoped storage fault",
        )?;
        session.fail_next_fixture_get(&file)?;
    }
    let response = session.send("GET", &path, &[("Authorization", &authorization)], None)?;
    response.expect_status("GET", &path, case.expected_status)?;
    let header =
        |name: &str| response.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default();
    if case.expected_status >= 400 {
        ensure(
            header("content-type").starts_with("application/json"),
            "file fault did not use a JSON error envelope",
        )?;
        let body = response.json()?;
        let code = if download_only {
            "BUSINESS_RULE_BLOCKED"
        } else if case.id == "TC_1729" {
            "CONFLICT"
        } else if case.id == "TC_1730" {
            "PERMISSION_DENIED"
        } else {
            "INTERNAL_ERROR"
        };
        failed(&body, code)?;
        expect_field(&body, "data", &Value::Null)?;
        if download_only {
            ensure(
                text(&body, "errorMessage")?.contains("下载"),
                "non-preview file did not give a download hint",
            )?;
        } else if case.id == "TC_1729" {
            ensure(
                text(&body, "errorMessage")?.contains("重新核对"),
                "file version conflict did not give a recheck hint",
            )?;
        }
        return Ok(());
    }
    ensure(response.body == PDF, "delivered PDF bytes differ from the frozen attachment")?;
    ensure(header("cache-control") == "private, no-store", "frozen PDF response is cacheable")?;
    let preview = case.url.ends_with("/preview");
    ensure(
        header("content-type") == if preview { "application/pdf" } else { "application/octet-stream" },
        "frozen attachment returned a mismatched media type",
    )?;
    if !copy || preview {
        ensure(
            header("x-content-type-options") == "nosniff",
            "frozen attachment lacks X-Content-Type-Options: nosniff",
        )?;
    }
    if !copy || !preview {
        ensure(
            header("content-disposition").starts_with(if preview { "inline" } else { "attachment" }),
            "frozen attachment returned a mismatched Content-Disposition",
        )?;
    }
    Ok(())
}

fn attach_other_file(sales: &SalesFixture<'_>, document: &str) -> Result<String> {
    let _serial = DATA_TRANSFER_TRIALS.lock().unwrap_or_else(|error| error.into_inner());
    let session = sales.base.session;
    let root = &sales.base.token;
    let transfer = create_transfer(session, root, "it-frozen-download-only-file", "customers", json!({}))?;
    let exported = exports::result(session, root, &transfer)?;
    expect_field(&exported, "file_name", &json!("客户目录.csv"))?;
    let completed = get_data(session, root, &format!("/account/data-transfers/{}", text(&transfer, "id")?))?;
    let id = text(&completed, "result_file_asset_id")?;
    let asset = get_data(session, root, &format!("/admin/file-assets/{id}"))?;
    expect_field(&asset, "content_type", &json!("application/octet-stream"))?;
    if asset["security_scan_status"] != "passed" && asset["security_scan_status"] != "content_checked" {
        let before = get_data(session, root, &format!("/admin/file-assets/{id}"))?;
        ok(&session.request(
            "PUT",
            &format!("/admin/file-assets/{id}/scan-result"),
            Some(root),
            Some(&json!({
                "version":before["version"], "security_scan_status":"passed",
            })),
            200,
        )?)?;
    }
    let response = session.request(
        "POST",
        "/admin/document-attachments",
        Some(root),
        Some(&json!({
            "document_id":document, "file_asset_id":id, "usage":"attachment",
        })),
        200,
    )?;
    ok(&response)?;
    expect_field(&response["data"], "file_asset_id", &json!(id))?;
    Ok(id.to_owned())
}
