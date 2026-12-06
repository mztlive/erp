use super::*;
use crate::client::HttpResponse;
use crate::spec::ABSENT_FIXTURE_ID;

const PDF: &[u8] = include_bytes!("../../../../../../e2e/fixtures/sample-contract.pdf");
// A 1 × 1 RGB PNG used as a portal product image.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144,
    119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 216, 20, 210, 8, 0, 3, 67, 1, 136, 156, 23, 39,
    48, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const BOUNDARY: &str = "erp-it-supplier-attachment";
const PORTAL_APPS: &str = "/supplier-portal/applications";
const UPLOAD_KEY: &str = "supplier-it-application-upload";

fn multipart(
    case: &Case,
    session: &TestSession,
    path: &str,
    token: &str,
    vars: &[(&str, &str)],
) -> Result<HttpResponse> {
    let arguments = bind_template(&case.payload, vars)?;
    let form: Value = serde_json::from_str(&arguments)?;
    send_form(session, &case.method, path, token, array(&form, "multipart")?)
}

fn send_form(
    session: &TestSession,
    method: &str,
    path: &str,
    token: &str,
    parts: &[Value],
) -> Result<HttpResponse> {
    let mut body = Vec::new();
    for part in parts {
        let name = string(part, "name")?;
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"").as_bytes(),
        );
        if let Some(file) = part["file"].as_str() {
            let filename = string(part, "filename")?;
            let mime = string(part, "content_type")?;
            body.extend_from_slice(
                format!("; filename=\"{filename}\"\r\nContent-Type: {mime}\r\n\r\n").as_bytes(),
            );
            match file {
                "fixture.pdf" => body.extend_from_slice(PDF),
                "fixture.png" => body.extend_from_slice(PNG),
                "invalid-plain-text" => {
                    body.extend_from_slice(b"Synthetic plain-text fixture without PDF header")
                },
                other => return Err(format!("unknown supplier multipart fixture {other}").into()),
            }
        } else {
            body.extend_from_slice(b"\r\n\r\n");
            body.extend_from_slice(string(part, "value")?.as_bytes());
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    let authorization = format!("Bearer {token}");
    let content_type = format!("multipart/form-data; boundary={BOUNDARY}");
    session.send(
        method,
        path,
        &[("authorization", &authorization), ("content-type", &content_type)],
        Some(&body),
    )
}

pub(super) fn supplier_assets(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let existing = if matches!(case.id.as_str(), "TC_1296" | "TC_1297") {
        Some(fixture.make_supplier(session)?)
    } else {
        None
    };
    let existing_id = match &existing {
        Some(existing) => string(&existing["data"], "supplier_id")?,
        None => "",
    };
    let mut vars = fixture.vars().to_vec();
    vars.extend([
        ("operation_key", "supplier-it-qualification"),
        ("supplier_id", existing_id),
        ("certificate_no", "IT-SUP-CERTIFICATE-01"),
        ("revised_supplier_name", "供应商新版资质档案"),
        ("pdf_file", "fixture.pdf"),
    ]);
    let path = bind_template(&case.url, &vars)?;
    let response = multipart(case, session, &path, &fixture.admin, &vars)?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    let result = response.json()?;
    if case.expected_status != 200 {
        error(&result, "INVALID_REQUEST", None)?;
        let message = string(&result, "errorMessage")?;
        let expected = if case.id == "TC_3119" { "重复" } else { "操作信息" };
        check(
            message.contains(expected),
            &format!("expected {expected} in multipart validation message, got {message}"),
        )?;
        let files = fixture.send(session, "GET", "/admin/file-assets", None, 200)?;
        return expect_field(&files["data"], "total", &json!(0));
    }
    expect_field(&result, "success", &json!(true))?;
    let id = string(&result["data"], "supplier_id")?;
    if case.id == "TC_1296" {
        check(id == existing_id, "multipart revision must retain supplier identity")?;
    }
    let detail = fixture.send(session, "GET", &format!("/admin/suppliers/{id}"), None, 200)?;
    let [certificate] = array(&detail["data"], "qualifications")? else {
        return Err("expected one registered supplier qualification".into());
    };
    expect_field(certificate, "certificate_no", &json!("IT-SUP-CERTIFICATE-01"))?;
    let asset = string(certificate, "attachment_id")?;
    check(
        !asset.starts_with("pending-file:"),
        "qualification must resolve temporary attachment to stored file ID",
    )?;
    let stored = fixture.send(session, "GET", &format!("/admin/file-assets/{asset}"), None, 200)?;
    expect_field(&stored["data"], "byte_size", &json!(PDF.len()))?;
    expect_field(&stored["data"], "content_type", &json!("application/pdf"))
}

pub(super) fn portal_draft(session: &TestSession, token: &str, name: &str, key: &str) -> Result<Value> {
    let response=session.request("POST","/supplier-portal/new-products",Some(token),Some(&json!({
        "idempotency_key":key,"input":{"name":name,"product_kind":"PHYSICAL","brand":{"raw_name":"测试品牌"},
            "category":{"raw_name":"测试/新品"},"skus":[{"row_id":"row-1","name":"测试 SKU","unit":{"raw_name":"件"},
                "ordering_code":key,"supply_terms":{"dropship_supply_price_gross":"15.00","bulk_supply_price_gross":"12.00",
                    "input_tax_rate":"0.13","bulk_minimum_order_quantity":"100","valid_from":BUSINESS_DATE},
                "reported_at":1796400000,"available_quantity":"20"}]}
    })),200)?;
    Ok(response["data"].clone())
}

fn upload_pdf(session: &TestSession, token: &str, id: &str) -> Result<Value> {
    let path = format!("{PORTAL_APPS}/{id}/files?expected_version=1&idempotency_key={UPLOAD_KEY}");
    let part = json!({"name":"file","file":"fixture.pdf","filename":"qualification.pdf","content_type":"application/pdf"});
    let response = send_form(session, "POST", &path, token, &[part])?;
    response.expect_status("POST", &path, 200)?;
    Ok(response.json()?["data"].clone())
}

pub(super) fn portal_assets(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = fixture.make_supplier(session)?;
    super::portal::open_account(session, &fixture, string(&supplier["data"], "supplier_id")?)?;
    let login = super::portal::credentials(session, super::portal::PASSWORD)?;
    let token = super::portal::token(&login)?;
    let draft = portal_draft(session, token, "供应商集成测试附件草稿", "supplier-it-attachment-draft")?;
    let id = string(&draft, "id")?;
    let mut asset_id = String::new();
    let mut unrelated_id = String::new();
    if matches!(case.id.as_str(), "TC_1465" | "TC_1466" | "TC_3287") {
        asset_id = string(&upload_pdf(session, token, id)?, "id")?.to_owned();
    }
    if case.id == "TC_3288" {
        let other = portal_draft(session, token, "另一测试附件草稿", "supplier-it-other-attachment-draft")?;
        unrelated_id = string(&upload_pdf(session, token, string(&other, "id")?)?, "id")?.to_owned();
    }
    let vars = [
        ("portal_application_id", id),
        ("operation_key", UPLOAD_KEY),
        ("file_id", asset_id.as_str()),
        ("offering_id", ABSENT_FIXTURE_ID),
        ("unrelated_file_id", unrelated_id.as_str()),
        ("pdf_file", "fixture.pdf"),
        ("plain_text_fixture", "invalid-plain-text"),
    ];
    let path = bind_template(&case.url, &vars)?;
    let result = if case.method == "POST" {
        multipart(case, session, &path, token, &vars)?
    } else {
        let authorization = format!("Bearer {token}");
        session.send(&case.method, &path, &[("authorization", &authorization)], None)?
    };
    result.expect_status(&case.method, &path, case.expected_status)?;
    if case.id == "TC_1465" {
        check(result.body == PDF, "portal did not return the original uploaded PDF bytes")?;
        for (header, expected) in [
            ("content-type", "application/pdf"),
            ("cache-control", "private, no-store"),
            ("x-content-type-options", "nosniff"),
        ] {
            check(
                result.headers.get(header).and_then(|header| header.to_str().ok()) == Some(expected),
                &format!("expected portal download {header}={expected}"),
            )?;
        }
        return Ok(());
    }
    let envelope = result.json()?;
    match case.id.as_str() {
        "TC_1463" | "TC_3286" => {
            let asset = &envelope["data"];
            let asset_id = string(asset, "id")?;
            expect_field(asset, "request_version", &json!(2))?;
            expect_field(asset, "byte_size", &json!(PDF.len()))?;
            expect_field(asset, "content_type", &json!("application/pdf"))?;
            if case.id == "TC_3286" {
                let replay = multipart(case, session, &path, token, &vars)?;
                replay.expect_status(&case.method, &path, 200)?;
                expect_field(&replay.json()?["data"], "id", &json!(asset_id))?;
            }
            let after = session.request("GET", &format!("{PORTAL_APPS}/{id}"), Some(token), None, 200)?;
            expect_field(&after["data"]["input"], "file_asset_ids", &json!([asset_id]))
        },
        "TC_1464" => error(&envelope, "QUERY_INVALID", None),
        "TC_1466" | "TC_3287" => error(&envelope, "INVALID_REQUEST", None),
        "TC_3284" | "TC_3285" => {
            error(&envelope, "INVALID_REQUEST", None)?;
            let after = session.request("GET", &format!("{PORTAL_APPS}/{id}"), Some(token), None, 200)?;
            expect_field(&after["data"]["input"], "file_asset_ids", &json!([]))
        },
        "TC_3288" => {
            error(&envelope, "NOT_FOUND", None)?;
            expect_field(&envelope, "data", &Value::Null)
        },
        _ => unreachable!(),
    }
}

pub(super) fn portal_image_for_review(session: &TestSession, token: &str, id: &str) -> Result<()> {
    let current = session.request("GET", &format!("{PORTAL_APPS}/{id}"), Some(token), None, 200)?;
    let version = current["data"]["version"].as_u64().ok_or("missing current supplier draft version")?;
    let path =
        format!("{PORTAL_APPS}/{id}/files?expected_version={version}&idempotency_key=it-portal-review-image");
    let part =
        json!({"name":"file","file":"fixture.png","filename":"product.png","content_type":"image/png"});
    let result = send_form(session, "POST", &path, token, &[part])?;
    result.expect_status("POST", &path, 200)?;
    string(&result.json()?["data"], "id")?;
    Ok(())
}

pub(super) fn admin_review_asset(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = super::offerings::physical_supplier(&fixture, session)?;
    super::portal::open_account(session, &fixture, string(&supplier["data"], "supplier_id")?)?;
    let login = super::portal::credentials(session, super::portal::PASSWORD)?;
    let token = super::portal::token(&login)?;
    let draft = portal_draft(session, token, "冻结 PDF 审核素材", "it-portal-review-draft")?;
    let id = string(&draft, "id")?;
    let file = upload_pdf(session, token, id)?;
    portal_image_for_review(session, token, id)?;
    let current = session.request("GET", &format!("{PORTAL_APPS}/{id}"), Some(token), None, 200)?;
    let submitted = session.request(
        "POST",
        &format!("{PORTAL_APPS}/{id}/submit"),
        Some(token),
        Some(&json!({
            "idempotency_key":"it-portal-submit-review-pdf","expected_version":current["data"]["version"]
        })),
        200,
    )?;
    expect_field(&submitted["data"], "status", &json!("SUBMITTED"))?;
    let path = bind_template(&case.url, &[("portal_application_id", id), ("file_id", string(&file, "id")?)])?;
    let authorization = format!("Bearer {}", fixture.admin);
    let result = session.send(&case.method, &path, &[("authorization", &authorization)], None)?;
    result.expect_status(&case.method, &path, case.expected_status)?;
    check(result.body == PDF, "specialist download did not return the uploaded original PDF bytes")?;
    for (field, expected) in [
        ("content-type", "application/pdf"),
        ("cache-control", "private, no-store"),
        ("x-content-type-options", "nosniff"),
    ] {
        check(
            result.headers.get(field).and_then(|value| value.to_str().ok()) == Some(expected),
            &format!("specialist download response should include {field} {expected}"),
        )?;
    }
    Ok(())
}
