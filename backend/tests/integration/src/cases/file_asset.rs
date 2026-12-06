//! File asset validation, storage and lifecycle contracts.

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, CaseHandler, RegisteredCase, bind_template, expect_field};

use super::commerce::fixtures::SalesFixture;
use super::operations_input::{data, exercise};

pub(super) const PDF: &[u8] = include_bytes!("../../../../../e2e/fixtures/sample-contract.pdf");
const BOUNDARY: &str = "erp-integration-file-asset-boundary";
const MIB: usize = 1024 * 1024;

pub fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .chain(LIFECYCLE)
        .chain(STORAGE_AND_ATTACHMENTS)
        .map(|&(id, expected_contract)| RegisteredCase {
            module: "file_asset",
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    if LIFECYCLE.iter().any(|&(id, _)| case.id == id) {
        return lifecycle(case, session, &admin);
    }
    if STORAGE_AND_ATTACHMENTS.iter().any(|&(id, _)| case.id == id) {
        return match case.id.as_str() {
            "TC_2195" | "TC_2199" => storage(case, session, &admin),
            "TC_510" => empty_attachments(case, session, &admin),
            _ => attachments(case, session),
        };
    }
    let response = match case.id.as_str() {
        "TC_489" | "TC_497" | "TC_505" | "TC_508" => {
            let ids = [
                ("missing_file_asset_id", ABSENT_FIXTURE_ID),
                ("file_asset_id", ABSENT_FIXTURE_ID),
                ("document_id", ABSENT_FIXTURE_ID),
            ];
            let url = bind_template(&case.url, &ids)?;
            let payload = if case.payload.is_empty() {
                None
            } else {
                Some(serde_json::from_str(&bind_template(&case.payload, &ids)?)?)
            };
            let body =
                session.request(&case.method, &url, Some(&admin), payload.as_ref(), case.expected_status)?;
            return match case.id.as_str() {
                "TC_489" => field_error(&body, "INVALID_REQUEST", "page_size"),
                "TC_497" => {
                    error(&body, "NOT_FOUND")?;
                    expect_field(&body, "data", &Value::Null)
                },
                "TC_505" => field_error(&body, "INVALID_REQUEST", "version"),
                "TC_508" => field_error(&body, "REQUEST_FIELD_INVALID", "usage"),
                _ => unreachable!(),
            };
        },
        "TC_2196" | "TC_2197" => upload_under_account(case, session, &admin)?,
        _ => {
            let uploader = upload_actor(case, session, &admin, true)?;
            upload_case(case, session, &uploader)?
        },
    };

    response.expect_status(&case.method, &case.url, case.expected_status)?;
    let body = response.json()?;
    expect_field(&body, "status", &json!(case.expected_status))?;
    let (code, message) = match case.id.as_str() {
        "TC_493" => ("INVALID_REQUEST", "未上传文件"),
        "TC_494" => ("INVALID_REQUEST", "5 MiB"),
        "TC_495" => ("INVALID_REQUEST", "到期时间格式无效"),
        "TC_2192" => ("INVALID_REQUEST", "格式不受支持"),
        "TC_2193" => ("INVALID_REQUEST", "文件不能为空"),
        "TC_2194" => ("INVALID_REQUEST", "文件格式不一致"),
        "TC_2196" => ("PERMISSION_DENIED", ""),
        "TC_2197" => ("RATE_LIMITED", ""),
        _ => unreachable!(),
    };
    error(&body, code)?;
    if !message.is_empty() && !body["errorMessage"].as_str().is_some_and(|text| text.contains(message)) {
        return Err(format!(
            "expected upload validation message containing {message}; got {}",
            body["errorMessage"]
        )
        .into());
    }
    if case.id == "TC_2197" {
        let wait = response
            .headers
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok());
        if !wait.is_some_and(|value| value > 0) {
            return Err("expected positive Retry-After from upload rate limit".into());
        }
    }
    let ledger = session.request("GET", "/admin/file-assets", Some(&admin), None, 200)?;
    expect_field(&ledger["data"], "total", &json!(0))
}

fn upload_under_account(case: &Case, session: &TestSession, admin: &str) -> Result<HttpResponse> {
    let token = upload_actor(case, session, admin, case.id == "TC_2197")?;
    if case.id == "TC_2197" {
        let empty_fixture = json!([{"name": "retention_class", "value": "long_term"}]);
        for _ in 0..10 {
            let response = send_form(session, &case.url, &token, &empty_fixture)?;
            response.expect_status("POST", &case.url, 400)?;
            error(&response.json()?, "INVALID_REQUEST")?;
        }
    }
    upload_case(case, session, &token)
}

fn upload_actor(case: &Case, session: &TestSession, admin: &str, eligible: bool) -> Result<String> {
    let permissions: &[&str] = if eligible { &["file_asset:create"] } else { &[] };
    let role = session.request(
        "POST",
        "/admin/roles",
        Some(admin),
        Some(&json!({
            "name": format!("上传测试角色 {}", case.id),
            "permissions": permissions,
        })),
        200,
    )?;
    let account = format!("it-asset-{}", case.id.to_ascii_lowercase());
    session.request(
        "POST",
        "/admin/admins",
        Some(admin),
        Some(&json!({
            "account": account, "name": "上传测试账号", "role_ids": [role["data"]],
            "password": session.admin_password(),
        })),
        200,
    )?;
    session.login(&account, session.admin_password())
}

fn upload_case(case: &Case, session: &TestSession, token: &str) -> Result<HttpResponse> {
    let form: Value = serde_json::from_str(&case.payload)?;
    send_form(session, &case.url, token, &form["multipart"])
}

fn send_form(session: &TestSession, path: &str, token: &str, form: &Value) -> Result<HttpResponse> {
    let mut bytes = Vec::new();
    for part in form.as_array().ok_or("upload fixture requires a multipart part list")? {
        let name = part["name"].as_str().ok_or("multipart part has no name")?;
        bytes.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"").as_bytes(),
        );
        if let Some(file) = part["file"].as_str() {
            let filename = part["filename"].as_str().ok_or("multipart file has no filename")?;
            let mime = part["content_type"].as_str().ok_or("multipart file has no content type")?;
            bytes.extend_from_slice(
                format!("; filename=\"{filename}\"\r\nContent-Type: {mime}\r\n\r\n").as_bytes(),
            );
            match file {
                "${pdf_fixture_file}" => bytes.extend_from_slice(PDF),
                "${png_fixture_file}" => bytes.extend_from_slice(PNG),
                "${empty_file_fixture}" => {},
                "${corrupt_pdf_fixture}" => bytes.extend_from_slice(b"Invalid document fixture"),
                "${pdf_file_5mib_plus_one}" => {
                    bytes.extend_from_slice(PDF);
                    bytes.resize(bytes.len() + 5 * MIB + 1 - PDF.len(), b' ');
                },
                _ => return Err(format!("unknown multipart fixture {file}").into()),
            }
        } else {
            bytes.extend_from_slice(b"\r\n\r\n");
            bytes.extend_from_slice(part["value"].as_str().ok_or("multipart text is missing")?.as_bytes());
        }
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    let authorization = format!("Bearer {token}");
    let content_type = format!("multipart/form-data; boundary={BOUNDARY}");
    session.send(
        "POST",
        path,
        &[("authorization", &authorization), ("content-type", &content_type)],
        Some(&bytes),
    )
}

fn error(body: &Value, code: &str) -> Result<()> {
    expect_field(body, "success", &json!(false))?;
    expect_field(body, "code", &json!(code))
}

fn field_error(body: &Value, code: &str, field: &str) -> Result<()> {
    error(body, code)?;
    if !body["fieldErrors"][field].as_str().is_some_and(|value| !value.is_empty()) {
        return Err(format!("expected a validation message for {field}").into());
    }
    Ok(())
}

const CONTRACTS: &[(&str, &str)] = &[
    ("TC_489", "code=INVALID_REQUEST，fieldErrors.page_size 非空"),
    ("TC_493", "code=INVALID_REQUEST，提示未上传文件"),
    ("TC_494", "文件大于 5 MiB 且整个请求小于 6 MiB，code=INVALID_REQUEST，提示文件大小上限"),
    ("TC_495", "code=INVALID_REQUEST，提示到期时间格式无效"),
    ("TC_497", "code=NOT_FOUND，data=null"),
    ("TC_505", "code=INVALID_REQUEST，fieldErrors.version 非空"),
    ("TC_508", "code=REQUEST_FIELD_INVALID，fieldErrors.usage 非空"),
    ("TC_2192", "code=INVALID_REQUEST，提示附件格式不受支持，无文件资产登记"),
    ("TC_2193", "code=INVALID_REQUEST，提示上传文件不能为空"),
    (
        "TC_2194",
        "以正常文件字段和合法 PDF 名称上传损坏文件，code=INVALID_REQUEST，提示核对文件格式，无文件资产落库",
    ),
    (
        "TC_2196",
        "使用有后台登录资格但没有文件上传权限的账号，code=PERMISSION_DENIED，文件资产和附件数量无新增",
    ),
    (
        "TC_2197",
        "前置为隔离实例中的同一账号在 60 秒内已提交 10 次被准入的上传请求，code=RATE_LIMITED，Retry-After 为正整数，当前请求没有登记资产",
    ),
];

fn lifecycle(case: &Case, session: &TestSession, token: &str) -> Result<()> {
    let uploader = upload_actor(case, session, token, true)?;
    match case.id.as_str() {
        "TC_488" => {
            let first = seed_upload(session, &uploader, "contract-initial.pdf", "application/pdf", false)?;
            let second = seed_upload(session, &uploader, "contract-new.pdf", "application/pdf", false)?;
            seed_upload(session, &uploader, "training-guide.pdf", "application/pdf", false)?;
            let quarantined =
                seed_upload(session, &uploader, "contract-quarantined.pdf", "application/pdf", false)?;
            set_scan(session, token, asset_id(&quarantined)?, 1, "quarantined")?;
            let body = session.request("GET", &case.url, Some(token), None, 200)?;
            expect_field(&body, "success", &json!(true))?;
            expect_field(&body["data"], "page", &json!(1))?;
            expect_field(&body["data"], "page_size", &json!(10))?;
            expect_field(&body["data"], "total", &json!(2))?;
            let Some([left, right]) = body["data"]["items"].as_array().map(Vec::as_slice) else {
                return Err("expected two matching file assets".into());
            };
            if ![left, right].iter().any(|item| item["id"] == first["id"])
                || ![left, right].iter().any(|item| item["id"] == second["id"])
                || left["created_at"].as_u64() < right["created_at"].as_u64()
                || [left, right].iter().any(|item| {
                    item.get("storage_object_key").is_some()
                        || item["security_scan_status"] != "content_checked"
                })
            {
                return Err("file asset page has incorrect filters, sorting or storage key visibility".into());
            }
            return Ok(());
        },
        "TC_490" | "TC_492" => {
            let expiry = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()
                + 24 * 60 * 60)
                .to_string();
            let form: Value = serde_json::from_str(&case.payload.replace("${future_unix_seconds}", &expiry))?;
            let response = send_form(session, &case.url, &uploader, &form["multipart"])?;
            let asset = uploaded(response, &case.url)?;
            if case.id == "TC_490" {
                expect_field(&asset, "file_name", &json!("contract.pdf"))?;
                expect_field(&asset, "content_type", &json!("application/pdf"))?;
                expect_field(&asset, "security_scan_status", &json!("content_checked"))?;
                expect_field(&asset, "sensitivity_class", &json!("general"))?;
                expect_field(&asset, "retention_class", &json!("long_term"))?;
            } else {
                expect_field(&asset, "retention_class", &json!("seven_days"))?;
                expect_field(&asset, "expires_at", &json!(expiry.parse::<u64>()?))?;
            }
            return Ok(());
        },
        _ => {},
    }

    let sensitive = case.id == "TC_496";
    let asset = seed_upload(session, &uploader, "contract.png", "image/png", sensitive)?;
    let id = asset_id(&asset)?;
    let detail_path = format!("/admin/file-assets/{id}");
    let preview_path = format!("{detail_path}/preview");
    let auth = format!("Bearer {token}");

    match case.id.as_str() {
        "TC_499" | "TC_501" => set_scan(session, token, id, 1, "quarantined")?,
        "TC_502" | "TC_503" | "TC_506" => set_scan(session, token, id, 1, "passed")?,
        "TC_2198" | "TC_2201" => {
            session.request(
                "POST",
                &format!("{detail_path}/destroy"),
                Some(token),
                Some(&json!({"version":1})),
                200,
            )?;
        },
        _ => {},
    }

    let path = bind_template(&case.url, &[("file_asset_id", id)])?;
    if case.id == "TC_498" {
        let response = session.send("GET", &path, &[("authorization", &auth)], None)?;
        response.expect_status("GET", &path, 200)?;
        for (key, expected) in [
            ("content-type", "image/png"),
            ("cache-control", "private, no-store"),
            ("x-content-type-options", "nosniff"),
        ] {
            if response.headers.get(key).and_then(|value| value.to_str().ok()) != Some(expected) {
                return Err(format!("unexpected file preview header {key}").into());
            }
        }
        if response.body != PNG {
            return Err("preview returned bytes different from the uploaded image".into());
        }
        return Ok(());
    }

    let before = session.request("GET", &detail_path, Some(token), None, 200)?;
    let audit_before =
        if case.id == "TC_2201" { Some(destroy_audit_count(session, token, id)?) } else { None };
    let payload = if case.payload.is_empty() { None } else { Some(serde_json::from_str(&case.payload)?) };
    let result = session.request(&case.method, &path, Some(token), payload.as_ref(), case.expected_status)?;
    let after = session.request("GET", &detail_path, Some(token), None, 200)?;
    let actual = &after["data"];

    match case.id.as_str() {
        "TC_496" => {
            expect_field(&result, "success", &json!(true))?;
            for key in ["storage_object_key", "content_hmac"] {
                expect_field(&result["data"], key, &json!(""))?;
            }
            expect_field(&result["data"], "id", &json!(id))?;
            expect_field(&result["data"], "sensitivity_class", &json!("sensitive"))?;
            expect_field(&result["data"], "public_url", &Value::Null)
        },
        "TC_499" | "TC_2198" => {
            error(&result, "BUSINESS_RULE_BLOCKED")?;
            expect_field(&result, "data", &Value::Null)?;
            if case.id == "TC_499"
                && !result["errorMessage"].as_str().is_some_and(|message| message.contains("安全"))
            {
                return Err("quarantined asset did not report a safety check failure".into());
            }
            Ok(())
        },
        "TC_500" | "TC_501" => {
            expect_field(&result, "success", &json!(true))?;
            expect_field(actual, "security_scan_status", &json!("passed"))?;
            let before_version = asset_version(&before["data"])?;
            expect_field(actual, "version", &json!(before_version + 1))?;
            expect_field(&result["data"], "version", &json!(before_version + 1))
        },
        "TC_504" => {
            expect_field(&result, "success", &json!(true))?;
            if !result["data"]["destroyed_at"].as_u64().is_some_and(|seconds| seconds > 0) {
                return Err("expected a nonempty destruction timestamp".into());
            }
            expect_field(actual, "destroyed_at", &result["data"]["destroyed_at"])?;
            expect_field(actual, "version", &json!(asset_version(&before["data"])? + 1))?;
            let preview = session.request("GET", &preview_path, Some(token), None, 422)?;
            error(&preview, "BUSINESS_RULE_BLOCKED")
        },
        "TC_502" | "TC_503" | "TC_506" | "TC_2200" | "TC_2201" => {
            let code = if case.expected_status == 409 { "CONFLICT" } else { "BUSINESS_RULE_BLOCKED" };
            error(&result, code)?;
            for key in ["version", "security_scan_status", "destroyed_at"] {
                expect_field(actual, key, &before["data"][key])?;
            }
            if let Some(before_count) = audit_before {
                let after_count = destroy_audit_count(session, token, id)?;
                if before_count != 1 || after_count != before_count {
                    return Err("retry changed the single successful file destruction audit".into());
                }
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}

fn set_scan(session: &TestSession, token: &str, id: &str, version: u64, status: &str) -> Result<()> {
    let path = format!("/admin/file-assets/{id}/scan-result");
    let body = session.request(
        "PUT",
        &path,
        Some(token),
        Some(&json!({
            "version": version, "security_scan_status": status,
        })),
        200,
    )?;
    expect_field(&body["data"], "security_scan_status", &json!(status))
}

pub(in crate::cases) fn seed_upload(
    session: &TestSession,
    token: &str,
    filename: &str,
    mime: &str,
    sensitive: bool,
) -> Result<Value> {
    let fixture = if mime == "image/png" { "${png_fixture_file}" } else { "${pdf_fixture_file}" };
    let form = json!([
        {"name":"file", "filename": filename, "content_type":mime, "file":fixture},
        {"name":"sensitivity_class","value":if sensitive {"sensitive"} else {"general"}},
    ]);
    let path = "/admin/file-assets/upload";
    uploaded(send_form(session, path, token, &form)?, path)
}

fn uploaded(response: HttpResponse, path: &str) -> Result<Value> {
    response.expect_status("POST", path, 200).map_err(|error| {
        if response.status == 500 {
            format!("CSV_BLOCKED object storage fixture failed during asset upload: {error}")
        } else {
            error.to_string()
        }
    })?;
    let body = response.json()?;
    expect_field(&body, "success", &json!(true))?;
    Ok(body["data"].clone())
}

fn asset_id(asset: &Value) -> Result<&str> {
    asset["id"].as_str().ok_or_else(|| "asset response omitted its ID".into())
}

fn asset_version(asset: &Value) -> Result<u64> {
    asset["version"].as_u64().ok_or_else(|| "asset response omitted its version".into())
}

fn destroy_audit_count(session: &TestSession, token: &str, id: &str) -> Result<u64> {
    let path =
        "/admin/audit-logs?action=file_asset.destroy&resource_type=file_asset&success=true&page_size=50";
    let body = session.request("GET", path, Some(token), None, 200)?;
    let entries = body["data"]["items"].as_array().ok_or("audit response omitted items")?;
    Ok(entries.iter().filter(|entry| entry["resource_id"] == id).count() as u64)
}

// A single white RGB pixel, used to compare the complete preview body.
pub(super) const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144,
    119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 255, 255, 63, 0, 5, 254, 2, 254, 13, 239,
    70, 184, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const LIFECYCLE: &[(&str, &str)] = &[
    (
        "TC_488",
        "success=true，status=200，分页项匹配文件名和扫描状态并按创建时间倒序，items 无 storage_object_key",
    ),
    (
        "TC_490",
        "success=true，status=200，使用 multipart/form-data，data.file_name=contract.pdf，content_type=application/pdf，security_scan_status=content_checked，sensitivity_class=general，retention_class=long_term",
    ),
    (
        "TC_492",
        "success=true，status=200，data.retention_class=seven_days，data.expires_at 为提供的未来秒级时间戳",
    ),
    (
        "TC_496",
        "success=true，status=200，前置为敏感资产，返回元数据且 storage_object_key 和 content_hmac 为空，public_url=null",
    ),
    (
        "TC_498",
        "返回原始字节，与已登记 PNG 一致，Content-Type=image/png，Cache-Control=private, no-store，X-Content-Type-Options=nosniff",
    ),
    ("TC_499", "前置为隔离状态的可预览类型文件，code=BUSINESS_RULE_BLOCKED，提示文件未通过安全检查"),
    (
        "TC_500",
        "success=true，status=200，前置为版本 1 且状态为 content_checked，data.security_scan_status=passed，版本增加",
    ),
    (
        "TC_501",
        "success=true，status=200，前置为版本 2 且状态为 quarantined，data.security_scan_status=passed，版本增加",
    ),
    ("TC_502", "前置为资产版本大于 1，code=CONFLICT，原扫描状态不变"),
    ("TC_503", "前置为版本 2 且状态为 passed，code=BUSINESS_RULE_BLOCKED，原扫描状态不变"),
    (
        "TC_504",
        "success=true，status=200，前置为版本 1 且未销毁，data.destroyed_at 非空且版本增加，重新预览返回业务规则拒绝",
    ),
    ("TC_506", "前置为文件版本大于 1 且未销毁，code=CONFLICT，销毁时间仍为空"),
    ("TC_2198", "前置为已销毁且 MIME 受支持的文件，code=BUSINESS_RULE_BLOCKED，data=null"),
    ("TC_2200", "前置为已登记版本 1 的待扫描文件，code=BUSINESS_RULE_BLOCKED，文件安全状态未修改"),
    (
        "TC_2201",
        "前置为首次销毁成功后资产处于版本 2，code=BUSINESS_RULE_BLOCKED，销毁时间和成功销毁审计条数保持原值",
    ),
];

fn storage(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let uploader = upload_actor(case, session, admin, true)?;
    if case.id == "TC_2195" {
        let before = session.object_count()?;
        let response = upload_case(case, session, &uploader)?;
        response.expect_status("POST", &case.url, case.expected_status)?;
        let body = response.json()?;
        expect_field(&body, "status", &json!(422))?;
        error(&body, "BUSINESS_RULE_BLOCKED")?;
        super::operations_input::check_message(&body, "到期")?;
        expect_field(
            &data(session, admin, "/admin/file-assets?file_name=contract.pdf")?,
            "total",
            &json!(0),
        )?;
        if session.object_count()? != before {
            return Err("the rejected upload left a test storage object behind".into());
        }
        return Ok(());
    }

    let asset = seed_upload(session, &uploader, "changed-contract.pdf", "application/pdf", false)?;
    let id = asset_id(&asset)?;
    let key = asset["storage_object_key"]
        .as_str()
        .filter(|key| !key.is_empty())
        .ok_or("general asset response did not expose its object key")?;
    let path = bind_template(&case.url, &[("file_asset_id", id)])?;
    let auth = format!("Bearer {admin}");
    let response = session.send("GET", &path, &[("authorization", &auth)], None)?;
    response.expect_status("GET", &path, 200)?;
    if response.body != PDF {
        return Err("fixture's archived bytes did not match the uploaded file".into());
    }
    let mut changed_pdf = PDF.to_vec();
    changed_pdf.extend_from_slice(b"\n");
    session.replace_fixture_object(key, &changed_pdf)?;
    let response = session.send("GET", &path, &[("authorization", &auth)], None)?;
    response.expect_status("GET", &path, case.expected_status)?;
    let body = response.json()?;
    expect_field(&body, "status", &json!(409))?;
    error(&body, "CONFLICT")?;
    super::operations_input::check_message(&body, "文件内容")?;
    expect_field(&body, "data", &Value::Null)
}

fn empty_attachments(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let document_id = "9406d3b1070c4e3790a4127f15a87594";
    let document = json!({
        "id": document_id,
        "document_type": "sales_order",
        "document_no": "IT-ATTACHMENTS-EMPTY",
    });
    session
        .request("POST", "/admin/business-documents", Some(admin), Some(&document), 200)
        .map_err(|error| format!("CSV_BLOCKED could not register the attachment-free document: {error}"))?;
    let registered = data(session, admin, &format!("/admin/business-documents/{document_id}"))?;
    expect_field(&registered, "id", &json!(document_id))?;
    let response = exercise(case, session, admin, &[("document_id", document_id)])?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response, "status", &json!(200))?;
    expect_field(&response, "data", &json!([]))
}

fn attachments(case: &Case, session: &TestSession) -> Result<()> {
    let sales =
        SalesFixture::new(session).map_err(|e| format!("CSV_BLOCKED attachment fixture setup: {e}"))?;
    let admin = &sales.base.token;
    let created = sales
        .create_draft("IT-DOCATTACH", 1)
        .map_err(|e| format!("CSV_BLOCKED could not create the sales order fixture: {e}"))?;
    let document_id = asset_id(&created)?;
    let list = format!("/admin/documents/{document_id}/attachments");
    let initial = data(session, admin, &list)?;
    match case.id.as_str() {
        "TC_491" => {
            let form: Value = serde_json::from_str(&case.payload.replace("${document_id}", document_id))?;
            let response = send_form(session, &case.url, admin, &form["multipart"])?;
            let asset = uploaded(response, &case.url)?;
            expect_field(&asset, "sensitivity_class", &json!("sensitive"))?;
            expect_field(&asset, "storage_object_key", &json!(""))?;
            expect_field(&asset, "content_hmac", &json!(""))?;
            expect_field(&asset, "public_url", &Value::Null)?;
            verify_attachment(&data(session, admin, &list)?, document_id, asset_id(&asset)?, "attachment")?;
        },
        "TC_507" | "TC_2202" => {
            let file = seed_upload(session, admin, "workflow-attachment.pdf", "application/pdf", false)?;
            let id = asset_id(&file)?;
            if case.id == "TC_2202" {
                attach(session, admin, document_id, id, "attachment")?;
            }
            let response =
                exercise(case, session, admin, &[("document_id", document_id), ("file_asset_id", id)])?;
            expect_field(&response, "success", &json!(true))?;
            let usage = if case.id == "TC_2202" { "manifest" } else { "attachment" };
            let body = &response["data"];
            expect_field(body, "document_id", &json!(document_id))?;
            expect_field(body, "file_asset_id", &json!(id))?;
            expect_field(body, "usage", &json!(usage))?;
            let after = data(session, admin, &list)?;
            verify_attachment(&after, document_id, id, usage)?;
            if case.id == "TC_2202" {
                verify_attachment(&after, document_id, id, "attachment")?;
            }
        },
        "TC_509" => {
            let baseline = initial.as_array().ok_or("expected attachment list")?.len();
            let one = seed_upload(session, admin, "first-attachment.pdf", "application/pdf", false)?;
            let two = seed_upload(session, admin, "second-attachment.pdf", "application/pdf", false)?;
            attach(session, admin, document_id, asset_id(&one)?, "attachment")?;
            std::thread::sleep(std::time::Duration::from_millis(1100));
            attach(session, admin, document_id, asset_id(&two)?, "attachment")?;
            let response = exercise(case, session, admin, &[("document_id", document_id)])?;
            expect_field(&response, "success", &json!(true))?;
            let rows =
                response["data"].as_array().ok_or("expected array of document attachment relations")?;
            if rows.len() != baseline + 2
                || rows[baseline]["file_asset_id"] != one["id"]
                || rows[baseline + 1]["file_asset_id"] != two["id"]
            {
                return Err("attachment relations were not returned in creation order".into());
            }
        },
        "TC_2203" => {
            let file = seed_upload(session, admin, "scoped-attachment.pdf", "application/pdf", false)?;
            attach(session, admin, document_id, asset_id(&file)?, "attachment")?;
            let (_, outsider) = sales
                .base
                .provision("it-attachment-outsider", &["sales_order:detail", "document_attachment:list"])?;
            let response =
                exercise(case, session, &outsider, &[("outside_scope_sales_order_id", document_id)])?;
            error(&response, "NOT_FOUND")?;
            expect_field(&response, "data", &Value::Null)?;
            verify_attachment(&data(session, admin, &list)?, document_id, asset_id(&file)?, "attachment")?;
        },
        _ => unreachable!(),
    }
    Ok(())
}

fn attach(session: &TestSession, token: &str, document_id: &str, file_id: &str, usage: &str) -> Result<()> {
    let response = session.request(
        "POST",
        "/admin/document-attachments",
        Some(token),
        Some(&json!({
            "document_id":document_id, "file_asset_id":file_id, "usage":usage,
        })),
        200,
    )?;
    expect_field(&response, "success", &json!(true))
}

fn verify_attachment(page: &Value, document_id: &str, asset_id: &str, usage: &str) -> Result<()> {
    let rows = page.as_array().ok_or("expected array of document attachment relations")?;
    let matches = rows
        .iter()
        .filter(|row| {
            row["document_id"] == document_id && row["file_asset_id"] == asset_id && row["usage"] == usage
        })
        .count();
    if matches != 1 {
        return Err(format!("expected one {usage} relation for {asset_id}, found {matches}").into());
    }
    Ok(())
}

const STORAGE_AND_ATTACHMENTS: &[(&str, &str)] = &[
    (
        "TC_491",
        "success=true，status=200，前置为有目标单据附件操作权，资产为 sensitive，storage_object_key 和 content_hmac 为空、public_url=null，单据附件列表包含新文件",
    ),
    (
        "TC_507",
        "success=true，status=200，前置为操作者上传的可转授文件和有附件操作资格的销售单，data.document_id、file_asset_id、usage 匹配请求，后续附件列表可见",
    ),
    ("TC_509", "success=true，status=200，按创建顺序返回当前单据的附件关系数组"),
    ("TC_510", "success=true，status=200，前置为有权且已登记的单据未关联任何附件，data=[]"),
    (
        "TC_2195",
        "code=BUSINESS_RULE_BLOCKED，提示短期策略需要到期时间，无文件资产记录，确认失败后已上传的对象应清理",
    ),
    (
        "TC_2199",
        "测试存储替身返回合法但校验指纹与原登记不一致的 PDF，code=CONFLICT，提示文件内容已变化，未交付文件字节",
    ),
    (
        "TC_2202",
        "前置为当前账号有附件和源销售单操作权，同一单据与文件已关联为 attachment，新关系 data.usage=manifest，原附件关系保持可读",
    ),
    ("TC_2203", "前置为销售单真实存在但当前账号没有该销售单详情范围，code=NOT_FOUND，data=null"),
];
