use std::io::{Cursor, Read, Write};

use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

use super::fixtures::{CommerceFixture, Multipart, PDF};
use super::{array, data_request, documented_request, request, text, version};

const DOCX_MIME: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const DOCX_TEXT: &str = "ERP integration contract template fixture";
const TEMPLATES: &str = "/admin/contract-templates";
const APPLICATIONS: &str = "/admin/contract-applications";
const COUNTERS: &str = "/admin/contract-number-counters";
const APPLICATION_KEY: &str = "42ac2726-59c8-4b07-b75f-f45dca15e001";
const SALES_PERMISSIONS: &[&str] = &[
    "contract_application:download",
    "contract_application:list",
    "contract_application:create",
    "contract_template:list",
];

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = CommerceFixture::new(session)?;
    let company = fixture.settlement_company()?;
    if matches!(
        case.id.as_str(),
        "TC_356" | "TC_357" | "TC_358" | "TC_2004" | "TC_2005" | "TC_2006" | "TC_2007" | "TC_2008"
    ) {
        return upload_case(case, &fixture, &company);
    }
    let template = create_template(&fixture, &company, "集成模板 A")?;
    let template_id = text(&template, "id")?;
    let mut vars = vec![
        ("contract_template_id", template_id),
        ("disabled_contract_template_id", template_id),
        ("idempotency_key", APPLICATION_KEY),
    ];
    match case.id.as_str() {
        "TC_359" | "TC_360" | "TC_2009" | "TC_2010" => {
            return template_status(case, &fixture, &template, &vars);
        },
        "TC_361" => {
            return assert_docx(&fixture, &bind_template(&case.url, &vars)?, &fixture.token, "FSY-S-SAMPLE");
        },
        "TC_1997" | "TC_1998" | "TC_1999" | "TC_2000" => {
            return template_listing(case, &fixture, &company, &template);
        },
        "TC_2001" | "TC_2002" | "TC_2003" | "TC_2020" => {
            return application_listing(case, &fixture, template_id);
        },
        "TC_2011" | "TC_2012" | "TC_2018" => {
            let permissions: &[&str] =
                if case.id == "TC_2018" { &["contract_template:manage"] } else { SALES_PERMISSIONS };
            let (_, limited) = fixture.provision("it-template-limited", permissions)?;
            let before = fixture.request("GET", COUNTERS, None)?;
            let response = documented_request(session, case, &limited, &vars)?;
            expect_field(&response, "code", &json!("PERMISSION_DENIED"))?;
            expect_field(&response, "data", &Value::Null)?;
            return compare_counter_state(&fixture, &before);
        },
        _ => {},
    }
    configure_counter(&fixture)?;
    let prior = match case.id.as_str() {
        "TC_368" | "TC_370" | "TC_2013" | "TC_2019" => {
            Some(apply_template(&fixture, &fixture.token, template_id, APPLICATION_KEY)?)
        },
        _ => None,
    };
    if let Some(prior) = &prior {
        vars.push(("contract_application_id", text(prior, "id")?));
    }
    if case.id == "TC_370" {
        let application = prior.as_ref().ok_or("missing contract application")?;
        return assert_docx(
            &fixture,
            &bind_template(&case.url, &vars)?,
            &fixture.token,
            text(application, "contract_no")?,
        );
    }
    if case.id == "TC_2014" {
        set_status(&fixture, &template, false)?;
    }
    if case.id == "TC_2015" {
        let company_data = fixture.request("GET", &format!("/admin/companies/{company}"), None)?;
        fixture.request(
            "PUT",
            &format!("/admin/companies/{company}"),
            Some(&json!({
                "party_no": company_data["party_no"], "legal_name": company_data["legal_name"],
                "version": company_data["version"], "status": "disabled",
            })),
        )?;
    }
    let counter_before = fixture.request("GET", COUNTERS, None)?;
    let outsider;
    let token = if case.id == "TC_2019" {
        (_, outsider) = fixture.provision("it-other-template-seller", SALES_PERMISSIONS)?;
        &outsider
    } else {
        &fixture.token
    };
    let response = documented_request(session, case, token, &vars)?;
    match case.id.as_str() {
        "TC_367" => {
            let data = &response["data"];
            text(data, "id")?;
            text(data, "contract_no")?;
            expect_field(data, "template_name", &template["name"])?;
            let after = fixture.request("GET", COUNTERS, None)?;
            let before_num = counter(&counter_before)?["last_sequence"]
                .as_u64()
                .ok_or("missing pre-application sequence")?;
            expect_field(counter(&after)?, "last_sequence", &json!(before_num + 1))
        },
        "TC_368" => {
            expect_field(&response, "data", prior.as_ref().ok_or("missing first application")?)?;
            compare_counter_state(&fixture, &counter_before)
        },
        "TC_369" => {
            expect_field(&response, "code", &json!("REQUEST_FIELD_INVALID"))?;
            text(&response["fieldErrors"], "command_id")?;
            compare_counter_state(&fixture, &counter_before)
        },
        "TC_2013" | "TC_2014" | "TC_2015" | "TC_2016" | "TC_2017" | "TC_2019" => {
            let code = match case.id.as_str() {
                "TC_2013" => "CONFLICT",
                "TC_2014" => "BUSINESS_RULE_BLOCKED",
                "TC_2019" => "NOT_FOUND",
                _ => "INVALID_REQUEST",
            };
            expect_field(&response, "code", &json!(code))?;
            if let Some(expected) = match case.id.as_str() {
                "TC_2014" => Some("停用"),
                "TC_2015" => Some("启用的公司"),
                "TC_2016" => Some("申请信息无效"),
                "TC_2017" => Some("用途"),
                _ => None,
            } {
                require_message(&response, expected)?;
            }
            compare_counter_state(&fixture, &counter_before)?;
            let unchanged = get_template(&fixture, template_id)?;
            expect_field(&unchanged, "id", &json!(template_id))
        },
        _ => Err(format!("unknown contract template case {}", case.id).into()),
    }
}

fn upload_case(case: &Case, fixture: &CommerceFixture<'_>, company: &str) -> Result<()> {
    if case.id == "TC_2007" {
        create_template(fixture, company, "已绑定 FSY 的模板")?;
    }
    let prior = fixture.request("GET", TEMPLATES, None)?;
    let counters = fixture.request("GET", COUNTERS, None)?;
    let token;
    let credential = if case.id == "TC_2008" {
        (_, token) = fixture.provision("it-template-seller", SALES_PERMISSIONS)?;
        &token
    } else {
        &fixture.token
    };
    let payload: Value = serde_json::from_str(&bind_template(
        &case.payload,
        &[("company_id", company), ("contract_pdf", "pdf"), ("contract_template_docx", "docx")],
    )?)?;
    let bytes = minimal_docx()?;
    let mut form = Multipart::default();
    for part in array(&payload, "multipart")? {
        let name = text(part, "name")?;
        if let Some(value) = part["value"].as_object() {
            form.text(name, &serde_json::to_string(value)?);
        } else {
            let mime = text(part, "content_type")?;
            form.file(name, text(part, "filename")?, mime, if mime == DOCX_MIME { &bytes } else { PDF });
        }
    }
    let response = form.send(fixture.session, &case.method, &case.url, credential)?;
    response.expect_status(&case.method, &case.url, case.expected_status)?;
    let response = response.json()?;
    if case.expected_status == 200 {
        expect_field(&response, "success", &json!(true))?;
        let data = &response["data"];
        let id = text(data, "id")?;
        expect_field(data, "name", &json!("集成测试合同模板"))?;
        expect_field(data, "company_id", &json!(company))?;
        expect_field(data, "group", &json!("FSY"))?;
        expect_field(data, "file_name", &json!("template.docx"))?;
        return assert_docx(fixture, &format!("{TEMPLATES}/{id}/sample"), &fixture.token, "FSY-S-SAMPLE");
    }
    let (code, message) = match case.id.as_str() {
        "TC_357" => ("INVALID_REQUEST", "DOCX"),
        "TC_358" => ("INVALID_REQUEST", "缺少"),
        "TC_2004" | "TC_2005" => ("INVALID_REQUEST", "非预期"),
        "TC_2007" => ("CONFLICT", "编号组"),
        "TC_2008" => ("PERMISSION_DENIED", ""),
        _ => return Err("unknown failed contract template upload".into()),
    };
    expect_field(&response, "success", &json!(false))?;
    expect_field(&response, "code", &json!(code))?;
    if !message.is_empty() {
        require_message(&response, message)?;
    }
    if fixture.request("GET", TEMPLATES, None)? != prior {
        return Err("rejected upload changed the template directory".into());
    }
    compare_counter_state(fixture, &counters)
}

fn template_status(
    case: &Case,
    fixture: &CommerceFixture<'_>,
    template: &Value,
    vars: &[(&str, &str)],
) -> Result<()> {
    let id = text(template, "id")?;
    let application = if case.id == "TC_2009" {
        configure_counter(fixture)?;
        Some(apply_template(fixture, &fixture.token, id, APPLICATION_KEY)?)
    } else {
        None
    };
    if matches!(case.id.as_str(), "TC_359" | "TC_2010") {
        set_status(fixture, template, false)?;
    }
    let before = get_template(fixture, id)?;
    let before_version = version(&before)?;
    let body = case
        .payload
        .replace("\"${record_version}\"", &before_version.to_string())
        .replace("\"${stale_version}\"", &version(template)?.to_string());
    let command: Value = serde_json::from_str(&body)?;
    let path = bind_template(&case.url, vars)?;
    let response =
        request(fixture.session, &case.method, &path, &fixture.token, Some(&command), case.expected_status)?;
    let after = get_template(fixture, id)?;
    if case.expected_status == 200 {
        expect_field(&after, "enabled", &command["enabled"])?;
        if version(&after)? <= before_version {
            return Err("template status change did not advance version".into());
        }
        expect_field(&after, "version", &response["data"]["version"])?;
    } else {
        expect_field(
            &response,
            "code",
            &json!(if case.id == "TC_360" { "REQUEST_FIELD_INVALID" } else { "CONFLICT" }),
        )?;
        if case.id == "TC_360" {
            text(&response["fieldErrors"], "version")?;
        }
        if before != after {
            return Err("rejected template status change mutated data".into());
        }
    }
    if let Some(application) = &application {
        let app_id = text(application, "id")?;
        assert_docx(
            fixture,
            &format!("{APPLICATIONS}/{app_id}/download"),
            &fixture.token,
            text(application, "contract_no")?,
        )?;
    }
    Ok(())
}

fn template_listing(case: &Case, fixture: &CommerceFixture<'_>, company: &str, first: &Value) -> Result<()> {
    let second = create_template(fixture, company, "集成模板 B")?;
    if case.id == "TC_1997" {
        set_status(fixture, &second, false)?;
        let response = documented_request(fixture.session, case, &fixture.token, &[])?;
        let [item] = array(&response["data"], "items")? else {
            return Err("default template list should contain only the enabled template".into());
        };
        return expect_field(item, "id", &first["id"]);
    }
    if case.id == "TC_1998" {
        create_template(fixture, company, "集成模板 C")?;
        create_template(fixture, company, "集成模板 D")?;
    }
    listing_assertions(
        case,
        fixture,
        TEMPLATES,
        "&include_disabled=true",
        if case.id == "TC_1998" { 4 } else { 2 },
    )
}

fn application_listing(case: &Case, fixture: &CommerceFixture<'_>, template_id: &str) -> Result<()> {
    configure_counter(fixture)?;
    if case.id == "TC_2020" {
        let (_, outsider) = fixture.provision("it-contract-outside-applicant", SALES_PERMISSIONS)?;
        let own = apply_template(fixture, &fixture.token, template_id, APPLICATION_KEY)?;
        apply_template(fixture, &outsider, template_id, APPLICATION_KEY)?;
        let response = documented_request(fixture.session, case, &fixture.token, &[])?;
        let [item] = array(&response["data"], "items")? else {
            return Err("contract applicant read another person's rows".into());
        };
        return expect_field(item, "id", &own["id"]);
    }
    let total = if case.id == "TC_2001" { 4 } else { 2 };
    for index in 0..total {
        let command_id = format!("42ac2726-59c8-4b07-b75f-f45dca15e00{index}");
        apply_template(fixture, &fixture.token, template_id, &command_id)?;
    }
    listing_assertions(case, fixture, APPLICATIONS, "", total)
}

fn listing_assertions(
    case: &Case,
    fixture: &CommerceFixture<'_>,
    path: &str,
    extras: &str,
    total: usize,
) -> Result<()> {
    let first = if matches!(case.id.as_str(), "TC_1998" | "TC_2001") {
        Some(fixture.request("GET", &format!("{path}?page=1&page_size=2{extras}"), None)?)
    } else {
        None
    };
    let response = documented_request(fixture.session, case, &fixture.token, &[])?;
    let page = &response["data"];
    let items = array(page, "items")?;
    expect_field(page, "total", &json!(total))?;
    match case.id.as_str() {
        "TC_1998" | "TC_2001" => {
            let first = first.ok_or("missing first page")?;
            let first_items = array(&first, "items")?;
            if first_items.len() != 2
                || items.len() != 2
                || first_items.iter().any(|prior| items.iter().any(|item| prior["id"] == item["id"]))
            {
                return Err("contract directory pages overlap or are incomplete".into());
            }
            expect_field(&first, "total", &page["total"])?;
            let replay = fixture.request("GET", &format!("{path}?page=1&page_size=2{extras}"), None)?;
            expect_field(&replay, "items", &first["items"])
        },
        "TC_1999" | "TC_2002" => expect_field(page, "items", &json!([])),
        "TC_2000" | "TC_2003" => {
            expect_field(page, "page_size", &json!(100))?;
            if items.len() > 100 {
                return Err("contract directory exceeded the maximum page size".into());
            }
            Ok(())
        },
        _ => Err("unknown contract directory pagination case".into()),
    }
}

fn create_template(fixture: &CommerceFixture<'_>, company: &str, name: &str) -> Result<Value> {
    let mut form = Multipart::default();
    form.text("command", &json!({"name": name, "company_id": company, "group": "FSY"}).to_string());
    form.file("file", "fixture-template.docx", DOCX_MIME, &minimal_docx()?);
    let response = form.send(fixture.session, "POST", TEMPLATES, &fixture.token)?;
    response.expect_status("POST", TEMPLATES, 200)?;
    let body = response.json()?;
    expect_field(&body, "success", &json!(true))?;
    Ok(body["data"].clone())
}

fn set_status(fixture: &CommerceFixture<'_>, template: &Value, enabled: bool) -> Result<Value> {
    let path = format!("{TEMPLATES}/{}/status", text(template, "id")?);
    fixture.request("POST", &path, Some(&json!({"version": version(template)?, "enabled": enabled})))
}

fn get_template(fixture: &CommerceFixture<'_>, id: &str) -> Result<Value> {
    let page = fixture.request("GET", &format!("{TEMPLATES}?include_disabled=true&page_size=100"), None)?;
    array(&page, "items")?
        .iter()
        .find(|row| row["id"] == id)
        .cloned()
        .ok_or_else(|| format!("template {id} missing from the directory").into())
}

fn apply_template(
    fixture: &CommerceFixture<'_>,
    token: &str,
    template_id: &str,
    command: &str,
) -> Result<Value> {
    data_request(
        fixture.session,
        "POST",
        APPLICATIONS,
        token,
        Some(&json!({"template_id": template_id, "command_id": command})),
    )
}

fn counter(rows: &Value) -> Result<&Value> {
    rows.as_array()
        .and_then(|items| items.iter().find(|row| row["group"] == "FSY"))
        .ok_or_else(|| "FSY counter missing".into())
}

fn configure_counter(fixture: &CommerceFixture<'_>) -> Result<()> {
    let rows = fixture.request("GET", COUNTERS, None)?;
    let row = counter(&rows)?;
    fixture.request(
        "POST",
        COUNTERS,
        Some(&json!({"group":"FSY", "year":row["year"], "last_sequence":row["last_sequence"]})),
    )?;
    Ok(())
}

fn compare_counter_state(fixture: &CommerceFixture<'_>, before: &Value) -> Result<()> {
    let current = fixture.request("GET", COUNTERS, None)?;
    if &current != before {
        return Err("rejected or replayed request advanced the annual contract counter".into());
    }
    Ok(())
}

fn require_message(body: &Value, fragment: &str) -> Result<()> {
    if !text(body, "errorMessage")?.contains(fragment) {
        return Err(format!("expected {fragment} in contract response, got {body}").into());
    }
    Ok(())
}

fn assert_docx(fixture: &CommerceFixture<'_>, path: &str, token: &str, number: &str) -> Result<()> {
    let bearer = format!("Bearer {token}");
    let response = fixture.session.send("GET", path, &[("authorization", &bearer)], None)?;
    response.expect_status("GET", path, 200)?;
    let mime = response.headers.get("content-type").and_then(|value| value.to_str().ok());
    let disposition = response.headers.get("content-disposition").and_then(|value| value.to_str().ok());
    if mime != Some(DOCX_MIME)
        || !disposition.is_some_and(|value| {
            value.starts_with("attachment;") && value.contains(&format!("{number}.docx"))
        })
    {
        return Err("downloaded Word contract has incorrect media type or attachment filename".into());
    }
    let mut docx = ZipArchive::new(Cursor::new(response.body))?;
    let mut contents = String::new();
    docx.by_name("word/document.xml")?.read_to_string(&mut contents)?;
    if !contents.contains(DOCX_TEXT) || !contents.contains("rIdErpNumber") {
        return Err("Word output lost template content or first-page header reference".into());
    }
    let file_names = docx.file_names().collect::<std::result::Result<Vec<_>, _>>()?;
    let stamped_header = file_names
        .into_iter()
        .find(|name| name.starts_with("word/erp-number-"))
        .ok_or("numbered header missing")?
        .into_owned();
    let mut header = String::new();
    docx.by_name(&stamped_header)?.read_to_string(&mut header)?;
    if !header.contains(&format!("<w:t>{number}</w:t>")) {
        return Err("Word header missing issued number".into());
    }
    Ok(())
}

fn minimal_docx() -> Result<Vec<u8>> {
    let body = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>{DOCX_TEXT}</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
    );
    let parts = [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><!-- fixture --></Relationships>"#,
        ),
        ("word/document.xml", &body),
    ];
    let mut docx = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, value) in parts {
        docx.start_file(name, SimpleFileOptions::default())?;
        docx.write_all(value.as_bytes())?;
    }
    Ok(docx.finish()?.into_inner())
}
