use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

use super::fixtures::{CUSTOMER_NAME, CommerceFixture, Multipart, PAYMENT_TERM_CODE, PAYMENT_TERM_NAME};
use super::{array, data_request, documented_request, request, text, version};

const UPLOAD: &str = "/admin/contracts/upload";
const IMPORTS: &str = "/admin/contract-imports";
const CONTRACTS: &str = "/admin/contracts";
const CONTRACT_NO: &str = "IT-RECOGNITION-2026-001";
const PAYMENT_QUOTE: &str = "Payment terms: Net 30 days after delivery";
const COMPANY_NAME: &str = "集成测试商务结算公司";
const KEY: &str = "it-contract-recognition-001";
const PDF_MIME: &str = "application/pdf";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let company = base.settlement_company()?;
    let pdf = signed_pdf("Original");

    match case.id.as_str() {
        "TC_344" => {
            let task = upload(&base, "contract.pdf", PDF_MIME, &pdf, Some(KEY), 200)?;
            assert_pending_task(&task)?;
            assert_no_archive(&base)
        },
        "TC_345" => {
            let response = upload(&base, "brand.png", "image/png", PNG, Some(KEY), 400)?;
            expect_fault(&response, "INVALID_REQUEST", "合同仅支持 PDF")?;
            assert_import_count(&base, 0)
        },
        "TC_346" => {
            let response = upload(&base, "contract.pdf", PDF_MIME, &pdf, None, 400)?;
            expect_fault(&response, "INVALID_REQUEST", "缺少导入信息")?;
            assert_import_count(&base, 0)
        },
        "TC_347" | "TC_348" => {
            let asset = base.upload_pdf("signed-contract.pdf")?;
            let response = documented_request(
                session,
                case,
                &base.token,
                &[
                    ("contract_no", CONTRACT_NO),
                    ("customer_id", &base.customer_id),
                    ("settlement_party_id", &company),
                    ("contract_pdf_file_id", &asset),
                    ("customer_name", CUSTOMER_NAME),
                    ("settlement_party_name", COMPANY_NAME),
                    ("payment_term_code", PAYMENT_TERM_CODE),
                    ("payment_term_name", PAYMENT_TERM_NAME),
                ],
            )?;
            if case.id == "TC_347" {
                expect_fault(&response, "INVALID_REQUEST", "通过 PDF 自动识别导入")?;
            } else {
                expect_field(&response, "code", &json!("REQUEST_FIELD_INVALID"))?;
                text(&response["fieldErrors"], "contract_no")?;
            }
            assert_no_archive(&base)
        },
        _ => imported_case(case, &base, &pdf),
    }
}

fn imported_case(case: &Case, base: &CommerceFixture<'_>, pdf: &[u8]) -> Result<()> {
    let session = base.session;
    let task = upload(base, "contract.pdf", PDF_MIME, pdf, Some(KEY), 200)?;
    assert_pending_task(&task)?;
    let id = text(&task, "id")?;
    let detail_path = format!("{IMPORTS}/{id}");
    let preview_path = format!("{detail_path}/preview");
    let confirm_path = format!("{detail_path}/confirm");

    match case.id.as_str() {
        "TC_375" => {
            let review = seed_review(base, id)?;
            expect_field(&review, "id", &json!(id))?;
            if !review["draft"].is_object()
                || review.get("storage_object_key").is_some()
                || review.get("ocr").is_some()
                || review.get("full_text").is_some()
            {
                return Err(format!("incorrect review detail fields: {review}").into());
            }
            Ok(())
        },
        "TC_377" => {
            let review = seed_review(base, id)?;
            let result = base.request("POST", &confirm_path, Some(&confirm_payload(&review)?))?;
            expect_field(&result, "status", &json!("succeeded"))?;
            expect_field(&result["result"], "file_asset_id", &task["source_file_asset_id"])?;
            let result_id = text(&result["result"], "id")?;
            let revision_id = text(&result["result"], "revision_id")?;
            let file_id = text(&result["result"], "file_asset_id")?;
            let rows = lookup(base)?;
            expect_field(&rows, "total", &json!(1))?;
            expect_field(&rows["items"][0], "id", &json!(result_id))?;
            let stored = base.request("GET", &format!("{CONTRACTS}/{result_id}"), None)?;
            expect_field(&stored, "current_revision_id", &json!(revision_id))?;
            let [revision] = array(&stored, "revisions")? else {
                return Err(format!("expected only the imported first revision, got {stored}").into());
            };
            expect_field(revision, "id", &json!(revision_id))?;
            check_pdf(base, &format!("{CONTRACTS}/{result_id}/files/{file_id}/preview"), pdf, false)
        },
        "TC_378" => {
            let response = documented_request(
                session,
                case,
                &base.token,
                &[
                    ("contract_import_id", id),
                    ("contract_no", CONTRACT_NO),
                    ("payment_term_name", PAYMENT_TERM_NAME),
                ],
            )?;
            expect_field(&response, "code", &json!("REQUEST_FIELD_INVALID"))?;
            text(&response["fieldErrors"], "version")?;
            expect_unchanged(base, &detail_path, &task)
        },
        "TC_379" => check_pdf(base, &preview_path, pdf, true),
        "TC_2025" | "TC_2026" => {
            let (_, stranger) = base.provision("contract-other-submitter", &["contract:create"])?;
            let mine = data_request(session, "GET", IMPORTS, &stranger, None)?;
            expect_field(&mine, "total", &json!(0))?;
            let response = documented_request(session, case, &stranger, &[("contract_import_id", id)])?;
            expect_field(&response, "code", &json!("NOT_FOUND"))?;
            expect_field(&response, "data", &Value::Null)
        },
        "TC_2027" => {
            let retry = upload(base, "contract.pdf", PDF_MIME, pdf, Some(KEY), 200)?;
            expect_field(&retry, "id", &task["id"])?;
            expect_field(&retry, "source_file_asset_id", &task["source_file_asset_id"])?;
            assert_import_count(base, 1)?;
            assert_no_archive(base)
        },
        "TC_2028" => {
            let response = documented_request(session, case, &base.token, &[("contract_import_id", id)])?;
            expect_fault(&response, "INVALID_REQUEST", "识别请求不接受手填字段")?;
            expect_unchanged(base, &detail_path, &task)
        },
        "TC_2033" => {
            let response = request(
                session,
                "POST",
                &confirm_path,
                &base.token,
                Some(&confirm_payload(&task)?),
                case.expected_status,
            )?;
            expect_field(&response, "code", &json!("CONFLICT"))?;
            expect_unchanged(base, &detail_path, &task)
        },
        "TC_2035" | "TC_2036" | "TC_2037" => {
            let review = seed_review(base, id)?;
            let mut command = confirm_payload(&review)?;
            match case.id.as_str() {
                "TC_2035" => {
                    command["fields"].as_object_mut().ok_or("missing editable fields")?.remove("signed_at");
                },
                "TC_2036" => {
                    command["fields"]["invoice_type"] = json!("未知发票");
                },
                _ => {
                    command["fields"]["valid_to"] = json!("2025-01-01");
                },
            }
            let response =
                request(session, "POST", &confirm_path, &base.token, Some(&command), case.expected_status)?;
            expect_field(&response, "code", &json!("INVALID_REQUEST"))?;
            expect_unchanged(base, &detail_path, &review)
        },
        _ => Err(format!("unexpected contract import case {}", case.id).into()),
    }
}

fn upload(
    base: &CommerceFixture<'_>,
    filename: &str,
    mime: &str,
    bytes: &[u8],
    key: Option<&str>,
    status: u16,
) -> Result<Value> {
    let command = key.map(|key| json!({"request_key": key}));
    upload_command(base, filename, mime, bytes, command.as_ref(), status)
}

fn upload_command(
    base: &CommerceFixture<'_>,
    filename: &str,
    mime: &str,
    bytes: &[u8],
    command: Option<&Value>,
    status: u16,
) -> Result<Value> {
    let mut form = Multipart::default();
    form.file("file", filename, mime, bytes);
    if let Some(command) = command {
        form.text("command", &command.to_string());
    }
    let response = form.send(base.session, "POST", UPLOAD, &base.token)?;
    response.expect_status("POST", UPLOAD, status)?;
    let parsed = response.json()?;
    expect_field(&parsed, "success", &json!(status == 200))?;
    Ok(if status == 200 { parsed["data"].clone() } else { parsed })
}

fn assert_pending_task(task: &Value) -> Result<()> {
    text(task, "id")?;
    text(task, "source_file_asset_id")?;
    version(task)?;
    expect_field(task, "status", &json!("ready"))?;
    expect_field(task, "result", &Value::Null)
}

fn expect_fault(response: &Value, code: &str, message: &str) -> Result<()> {
    expect_field(response, "code", &json!(code))?;
    if !text(response, "errorMessage")?.contains(message) {
        return Err(format!("expected error message containing {message}, got {response}").into());
    }
    Ok(())
}

fn assert_import_count(base: &CommerceFixture<'_>, count: u64) -> Result<()> {
    let rows = base.request("GET", IMPORTS, None)?;
    expect_field(&rows, "total", &json!(count))
}

fn lookup(base: &CommerceFixture<'_>) -> Result<Value> {
    base.request("GET", &format!("{CONTRACTS}?contract_no={CONTRACT_NO}"), None)
}

fn assert_no_archive(base: &CommerceFixture<'_>) -> Result<()> {
    let contracts = lookup(base)?;
    expect_field(&contracts, "total", &json!(0))?;
    expect_field(&contracts, "items", &json!([]))
}

fn expect_unchanged(base: &CommerceFixture<'_>, detail_path: &str, before: &Value) -> Result<()> {
    let after = base.request("GET", detail_path, None)?;
    for field in ["version", "status", "source_file_asset_id", "result"] {
        expect_field(&after, field, &before[field])?;
    }
    assert_no_archive(base)
}

fn seed_review(base: &CommerceFixture<'_>, id: &str) -> Result<Value> {
    base.session.seed_contract_recognition(id, &recognized_fields())?;
    let task = base.request("GET", &format!("{IMPORTS}/{id}"), None)?;
    expect_field(&task, "status", &json!("review"))?;
    Ok(task)
}

fn confirm_payload(task: &Value) -> Result<Value> {
    Ok(json!({"version": version(task)?, "fields": recognized_fields()}))
}

fn recognized_fields() -> Value {
    json!({
        "contract_no": CONTRACT_NO, "payment_terms": "货到 30 天",
        "customer_name": CUSTOMER_NAME, "company_name": COMPANY_NAME,
        "settlement_name": COMPANY_NAME, "invoice_type": "增值税专用发票",
        "tax_point": "13%", "signed_at": "2026-01-01", "valid_from": "2026-01-01", "valid_to": "长期"
    })
}

fn check_pdf(base: &CommerceFixture<'_>, path: &str, pdf: &[u8], inline: bool) -> Result<()> {
    let authorization = format!("Bearer {}", base.token);
    let response = base.session.send("GET", path, &[("authorization", &authorization)], None)?;
    response.expect_status("GET", path, 200)?;
    let content_type = response.headers.get("content-type").and_then(|value| value.to_str().ok());
    let disposition = response.headers.get("content-disposition").and_then(|value| value.to_str().ok());
    if content_type != Some(PDF_MIME) || response.body != pdf {
        return Err(format!("GET {path} did not return the uploaded signed PDF").into());
    }
    if inline && !disposition.is_some_and(|value| value.starts_with("inline")) {
        return Err(format!("GET {path} expected inline content-disposition, got {disposition:?}").into());
    }
    Ok(())
}

// A single-page PDF with the case-specific contract number and signing line in the content stream.
fn signed_pdf(revision: &str) -> Vec<u8> {
    use std::fmt::Write;
    let stream = format!(
        "BT /F1 14 Tf 40 700 Td (Contract {CONTRACT_NO} {revision}) Tj 0 -22 Td (Signed by both parties on 2026-01-01) Tj 0 -22 Td ({PAYMENT_QUOTE}) Tj ET\n"
    );
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
    ];
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        write!(pdf, "{} 0 obj\n{object}\nendobj\n", index + 1).expect("write to PDF string");
    }
    let xref = pdf.len();
    write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).expect("write to PDF string");
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ").expect("write to PDF string");
    }
    write!(pdf, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1)
        .expect("write to PDF string");
    pdf.into_bytes()
}

const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4, 0, 0, 0, 181,
    28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 252, 255, 31, 0, 3, 3, 2, 0, 238, 254, 95, 241, 0,
    0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

pub(super) fn formal(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    base.settlement_company()?;
    let original_pdf = signed_pdf("Original");
    let original_task = upload(&base, "signed-original.pdf", PDF_MIME, &original_pdf, Some(KEY), 200)?;
    let task_id = text(&original_task, "id")?;
    let review = seed_review(&base, task_id)?;
    let path = format!("{IMPORTS}/{task_id}/confirm");
    let original_command = confirm_payload(&review)?;
    if case.id == "TC_2034" || case.id == "TC_2030" {
        let task_path = format!("{IMPORTS}/{task_id}");
        if case.id == "TC_2030" {
            let result = documented_request(session, case, &base.token, &[("contract_import_id", task_id)])?;
            expect_field(&result, "data", &review)?;
        } else {
            let mut stale = original_command;
            stale["version"] = original_task["version"].clone();
            let result = request(session, "POST", &path, &base.token, Some(&stale), case.expected_status)?;
            expect_field(&result, "code", &json!("CONFLICT"))?;
        }
        return expect_unchanged(&base, &task_path, &review);
    }

    let confirmed = base.request("POST", &path, Some(&original_command))?;
    expect_field(&confirmed, "status", &json!("succeeded"))?;
    let archived = &confirmed["result"];
    let id = text(archived, "id")?;
    let contract_path = format!("{CONTRACTS}/{id}");
    let before = base.request("GET", &contract_path, None)?;
    let saved_file = text(archived, "file_asset_id")?;
    expect_field(archived, "file_asset_id", &original_task["source_file_asset_id"])?;
    expect_field(&before, "current_revision_id", &archived["revision_id"])?;
    expect_field(&lookup(&base)?, "total", &json!(1))?;

    match case.id.as_str() {
        "TC_2038" | "TC_2039" => {
            let mut command = original_command;
            if case.id == "TC_2039" {
                command["fields"]["contract_no"] = json!("IT-RECOGNITION-OTHER");
            }
            let result = request(session, "POST", &path, &base.token, Some(&command), case.expected_status)?;
            if case.id == "TC_2038" {
                expect_field(&result["data"], "result", archived)?;
                expect_field(&result["data"], "status", &json!("succeeded"))?;
            } else {
                expect_field(&result, "code", &json!("CONFLICT"))?;
                let conflicting =
                    base.request("GET", &format!("{CONTRACTS}?contract_no=IT-RECOGNITION-OTHER"), None)?;
                expect_field(&conflicting, "total", &json!(0))?;
            }
            let current = base.request("GET", &contract_path, None)?;
            check_formal(&current, &before)?;
            expect_field(&lookup(&base)?, "total", &json!(1))
        },
        "TC_3446" | "TC_3447" | "TC_3448" | "TC_2022" => revision_case(case, &base, &before, saved_file),
        "TC_349" => {
            let result = documented_request(session, case, &base.token, &[("contract_id", id)])?;
            let data = &result["data"];
            expect_field(data, "id", &json!(id))?;
            expect_field(data, "contract_no", &json!(CONTRACT_NO))?;
            expect_field(data, "status", &json!("EFFECTIVE"))?;
            expect_field(data, "version", &before["version"])
        },
        "TC_371" => {
            let result = documented_request(
                session,
                case,
                &base.token,
                &[("contract_id", id), ("contract_file_id", saved_file)],
            )?;
            expect_field(&result["data"], "id", &json!(saved_file))?;
            version(&result["data"])?;
            Ok(())
        },
        "TC_372" => {
            let path = bind_template(&case.url, &[("contract_id", id), ("contract_file_id", saved_file)])?;
            check_pdf(&base, &path, &original_pdf, true)
        },
        "TC_2021" => {
            let (_, token) = base.provision("it-contract-unrelated-sales", &["contract:detail"])?;
            let response = documented_request(session, case, &token, &[("contract_id", id)])?;
            expect_field(&response, "code", &json!("NOT_FOUND"))?;
            expect_field(&response, "data", &Value::Null)
        },
        _ => formal_command(case, &base, &before),
    }
}

fn formal_command(case: &Case, base: &CommerceFixture<'_>, original: &Value) -> Result<()> {
    let id = text(original, "id")?;
    let path = format!("{CONTRACTS}/{id}");
    let initial = version(original)?;
    let target = if matches!(case.id.as_str(), "TC_339" | "TC_340" | "TC_2023" | "TC_2024") {
        Some(base.provision("it-contract-share-recipient", &["contract:detail"])?.0)
    } else {
        None
    };
    let before =
        if matches!(case.id.as_str(), "TC_2023" | "TC_2024") {
            let target = target.as_ref().ok_or("missing qualified contract sales account")?;
            let newer = base.request("PUT", &format!("{path}/sales-access"), Some(&json!({
            "version": initial, "shared_sales_user_ids": [target], "change_reason":"更新共享生成新版本",
        })))?;
            if version(&newer)? <= initial {
                return Err("sharing contract did not advance version".into());
            }
            newer
        } else {
            original.clone()
        };
    let replacement = if matches!(case.id.as_str(), "TC_350" | "TC_351") {
        Some(base.upload_pdf("signed-other-contract.pdf")?)
    } else {
        None
    };
    let result = documented_formal(case, base, &before, initial, replacement.as_deref(), target.as_deref())?;
    let after = base.request("GET", &path, None)?;
    match case.id.as_str() {
        "TC_339" => {
            let target = target.ok_or("missing contract share user")?;
            expect_field(&result["data"], "shared_sales_user_ids", &json!([target]))?;
            expect_field(&after, "shared_sales_user_ids", &result["data"]["shared_sales_user_ids"])?;
            expect_field(&after, "version", &result["data"]["version"])?;
            if version(&after)? <= initial {
                return Err("contract sharing did not advance version".into());
            }
            expect_field(&after, "current_revision_id", &original["current_revision_id"])
        },
        "TC_352" => {
            expect_field(&result["data"], "status", &json!("TERMINATED"))?;
            expect_field(&after, "status", &json!("TERMINATED"))?;
            expect_field(&after, "version", &result["data"]["version"])?;
            expect_field(&after, "revisions", &before["revisions"])
        },
        "TC_350" => {
            expect_fault(&result, "INVALID_REQUEST", "必须通过 PDF 自动识别导入")?;
            check_formal(&after, &before)
        },
        "TC_340" | "TC_351" | "TC_353" => {
            expect_field(&result, "code", &json!("REQUEST_FIELD_INVALID"))?;
            text(&result["fieldErrors"], "version")?;
            check_formal(&after, &before)
        },
        "TC_2023" | "TC_2024" => {
            expect_field(&result, "code", &json!("CONFLICT"))?;
            check_formal(&after, &before)
        },
        _ => Err(format!("unknown formal contract fixture {}", case.id).into()),
    }
}

fn documented_formal(
    case: &Case,
    base: &CommerceFixture<'_>,
    before: &Value,
    initial: u64,
    asset: Option<&str>,
    target: Option<&str>,
) -> Result<Value> {
    let version_current = version(before)?.to_string();
    let version_old = initial.to_string();
    let vars = [
        ("contract_id", text(before, "id")?),
        ("record_version", &version_current),
        ("stale_version", &version_old),
        ("contract_pdf_file_id", asset.unwrap_or("unused")),
        ("target_sales_user_id", target.unwrap_or("unused")),
        ("customer_name", CUSTOMER_NAME),
        ("settlement_party_name", COMPANY_NAME),
        ("payment_term_code", PAYMENT_TERM_CODE),
        ("payment_term_name", PAYMENT_TERM_NAME),
    ];
    let url = bind_template(&case.url, &vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    if let Some(version) = payload.get_mut("version") {
        *version = json!(version.as_str().ok_or("missing bound version")?.parse::<u64>()?);
    }
    request(base.session, &case.method, &url, &base.token, Some(&payload), case.expected_status)
}

fn revision_case(
    case: &Case,
    base: &CommerceFixture<'_>,
    original: &Value,
    original_file: &str,
) -> Result<()> {
    let id = text(original, "id")?;
    let contract_path = format!("{CONTRACTS}/{id}");
    let target = json!({"contract_id":id, "version":version(original)?});
    let first = upload_revision(base, &target, "it-contract-revision-first", "First amendment")?;
    let first_task = text(&first, "id")?;
    if case.id == "TC_3446" {
        return check_formal(&base.request("GET", &contract_path, None)?, original);
    }

    let other = if case.id == "TC_3448" {
        Some(upload_revision(base, &target, "it-contract-revision-concurrent", "Concurrent amendment")?)
    } else {
        None
    };
    let confirmed = confirm_review(base, first_task)?;
    expect_field(&confirmed, "status", &json!("succeeded"))?;
    expect_field(&confirmed["result"], "id", &json!(id))?;
    expect_field(&confirmed["result"], "revision_no", &json!(2))?;
    expect_field(&confirmed["result"], "file_asset_id", &first["source_file_asset_id"])?;
    let latest = base.request("GET", &contract_path, None)?;
    expect_field(&latest, "current_revision_id", &confirmed["result"]["revision_id"])?;
    let [new, old] = array(&latest, "revisions")? else {
        return Err("expected exactly two formal contract revisions".into());
    };
    expect_field(new, "contract_pdf_file_id", &first["source_file_asset_id"])?;
    expect_field(old, "contract_pdf_file_id", &json!(original_file))?;
    expect_field(old, "id", &original["current_revision_id"])?;
    expect_field(&lookup(base)?, "total", &json!(1))?;

    if let Some(other) = other {
        let other_id = text(&other, "id")?;
        let review = seed_review(base, other_id)?;
        let result = request(
            base.session,
            "POST",
            &format!("{IMPORTS}/{other_id}/confirm"),
            &base.token,
            Some(&confirm_payload(&review)?),
            case.expected_status,
        )?;
        expect_field(&result, "code", &json!("CONFLICT"))?;
        return check_formal(&base.request("GET", &contract_path, None)?, &latest);
    }
    if case.id == "TC_2022" {
        let asset = base.upload_pdf("historical-manual-revision.pdf")?;
        let result = documented_formal(case, base, &latest, version(original)?, Some(&asset), None)?;
        expect_fault(&result, "INVALID_REQUEST", "必须通过 PDF 自动识别导入")?;
        return check_formal(&base.request("GET", &contract_path, None)?, &latest);
    }
    check_pdf(
        base,
        &format!("{CONTRACTS}/{id}/files/{original_file}/preview"),
        &signed_pdf("Original"),
        false,
    )
}

fn upload_revision(base: &CommerceFixture<'_>, target: &Value, key: &str, label: &str) -> Result<Value> {
    let upload = upload_command(
        base,
        "signed-amendment.pdf",
        PDF_MIME,
        &signed_pdf(label),
        Some(&json!({"request_key":key,"revision_target":target})),
        200,
    )?;
    assert_pending_task(&upload)?;
    expect_field(&upload, "revision_target", target)?;
    Ok(upload)
}

fn confirm_review(base: &CommerceFixture<'_>, id: &str) -> Result<Value> {
    let review = seed_review(base, id)?;
    base.request("POST", &format!("{IMPORTS}/{id}/confirm"), Some(&confirm_payload(&review)?))
}

fn check_formal(after: &Value, before: &Value) -> Result<()> {
    for field in ["version", "status", "current_revision_id", "revisions", "shared_sales_user_ids"] {
        expect_field(after, field, &before[field])?;
    }
    Ok(())
}

pub fn archive_for_customer(base: &CommerceFixture<'_>) -> Result<Value> {
    let task = upload(base, "signed-original.pdf", PDF_MIME, &signed_pdf("Original"), Some(KEY), 200)?;
    let confirmed = confirm_review(base, text(&task, "id")?)?;
    expect_field(&confirmed, "status", &json!("succeeded"))?;
    expect_field(&confirmed["result"], "file_asset_id", &task["source_file_asset_id"])?;
    let id = text(&confirmed["result"], "id")?;
    base.request("GET", &format!("{CONTRACTS}/{id}"), None)
}

pub(super) fn revise_archived(base: &CommerceFixture<'_>, contract: &Value) -> Result<Value> {
    let id = text(contract, "id")?;
    let target = json!({"contract_id": id, "version": version(contract)?});
    let task = upload_revision(base, &target, "it-contract-sales-new-revision", "Sales contract amendment")?;
    let applied = confirm_review(base, text(&task, "id")?)?;
    expect_field(&applied, "status", &json!("succeeded"))?;
    let after = base.request("GET", &format!("{CONTRACTS}/{id}"), None)?;
    expect_field(&after, "current_revision_id", &applied["result"]["revision_id"])?;
    if after["current_revision_id"] == contract["current_revision_id"] {
        return Err("contract revision did not advance".into());
    }
    Ok(after)
}

pub(super) fn recognition(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_376" {
        session.enable_contract_recognition_provider()?;
    }
    let base = CommerceFixture::new(session)?;
    base.settlement_company()?;
    let task = upload(&base, "signed-contract.pdf", PDF_MIME, &signed_pdf("Original"), Some(KEY), 200)?;
    let id = text(&task, "id")?;
    let asset = text(&task, "source_file_asset_id")?;
    let detail_path = format!("{IMPORTS}/{id}");
    let run_path = format!("{detail_path}/run");
    let vars = [("contract_import_id", id)];

    if case.id == "TC_2029" {
        session.seed_commerce_history("contract_processing", id, None)?;
        let before = base.request("GET", &detail_path, None)?;
        expect_field(&before, "status", &json!("processing"))?;
        text_number(&before, "recoverable_at")?;
        let result = documented_request(session, case, &base.token, &vars)?;
        expect_field(&result, "code", &json!("CONFLICT"))?;
        return expect_unchanged(&base, &detail_path, &before);
    }

    if matches!(case.id.as_str(), "TC_2031" | "TC_2032") {
        session.fail_next_fixture_get(asset)?;
        let started = base.request("POST", &run_path, None)?;
        expect_field(&started, "status", &json!("processing"))?;
        let failed = terminal_import(&base, &detail_path)?;
        expect_field(&failed, "status", &json!("failed"))?;
        expect_field(&failed["failure"], "code", &json!("SOURCE_UNAVAILABLE"))?;
        if !text(&failed["failure"], "message")?.contains("合同文件读取失败") {
            return Err(format!("stored link failure did not provide a safe retry message: {failed}").into());
        }
        text_number(&failed, "recoverable_at")?;
        if case.id == "TC_2032" {
            let result = documented_request(session, case, &base.token, &vars)?;
            expect_field(&result, "data", &failed)?;
        } else {
            let result = documented_request(session, case, &base.token, &vars)?;
            expect_field(&result["data"], "id", &json!(id))?;
            expect_field(&result["data"], "source_file_asset_id", &json!(asset))?;
            expect_field(&result["data"], "status", &json!("processing"))?;
            if version(&result["data"])? <= version(&failed)? {
                return Err("retry did not claim a new version of the existing recognition task".into());
            }
            let _ = terminal_import(&base, &detail_path)?;
        }
        return assert_no_archive(&base);
    }

    let result = documented_request(session, case, &base.token, &vars)?;
    expect_field(&result["data"], "status", &json!("processing"))?;
    let after = terminal_import(&base, &detail_path)?;
    assert_no_archive(&base)?;
    if after["status"] == "failed" && after["failure"]["code"] == "OCR_NOT_CONFIGURED" {
        return Err("CSV_BLOCKED real contract recognition was started and returned OCR_NOT_CONFIGURED; the external OCR provider is unavailable in this test host".into());
    }
    if after["status"] == "failed" {
        return Err(
            format!("contract recognition failed in stage {}: {}", after["stage"], after["failure"]).into()
        );
    }
    expect_field(&after, "status", &json!("review"))?;
    expect_field(&after, "id", &json!(id))?;
    expect_field(&after, "source_file_asset_id", &json!(asset))?;
    expect_field(&after, "result", &Value::Null)?;
    expect_field(&after, "failure", &Value::Null)?;
    expect_field(&after["draft"]["fields"], "contract_no", &json!(CONTRACT_NO))?;
    expect_field(&after["draft"]["fields"], "signed_at", &json!("2026-01-01"))?;
    expect_field(&after["draft"]["fields"], "payment_terms", &json!("货到 30 天"))?;
    expect_field(&after["extraction"]["fields"]["payment_terms"], "quote", &json!(PAYMENT_QUOTE))?;
    expect_field(&after["extraction"]["fields"]["payment_terms"], "page", &json!(1))?;
    if version(&after)? <= version(&task)? {
        return Err(
            format!("completed recognition did not persist an editable, versioned draft: {after}").into()
        );
    }
    Ok(())
}

fn text_number(body: &Value, field: &str) -> Result<u64> {
    body[field]
        .as_u64()
        .filter(|number| *number > 0)
        .ok_or_else(|| format!("missing positive {field}").into())
}

fn terminal_import(base: &CommerceFixture<'_>, path: &str) -> Result<Value> {
    let started = std::time::Instant::now();
    loop {
        let task = base.request("GET", path, None)?;
        match text(&task, "status")? {
            "review" | "failed" | "succeeded" => return Ok(task),
            "processing" if started.elapsed() < std::time::Duration::from_secs(12) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            },
            _ => return Err(format!("recognition task did not reach a terminal result: {task}").into()),
        }
    }
}
