use serde_json::{Value, json};

use super::{Admin, changed, empty, error, message_contains, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const PARTIES: &str = "/admin/parties";
const PARTY_NO: &str = "IT-TEST-PARTY";
const PARTY_NAME: &str = "集成测试往来主体";
const BANK_NO: &str = "IT-BANK-1";

pub(super) fn create_party(admin: &Admin<'_>, code: &str) -> Result<Value> {
    admin.send(
        "POST",
        PARTIES,
        &json!({
            "party_no": code, "legal_name": format!("{code} 测试主体"), "change_reason": "集成测试新建"
        }),
    )
}

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    match case.id.as_str() {
        "TC_687" => verify_filtered_order(case, &admin),
        "TC_688" => assert_sort_error(&admin.case(case, &[], &[])?),
        "TC_689" => {
            let response = admin.case(case, &[("new_party_no", PARTY_NO)], &[])?;
            let data = &response["data"];
            let id = text(data, "id")?;
            text(data, "current_revision_id")?;
            expect_field(data, "party_kind", &json!("enterprise"))?;
            expect_field(data, "status", &json!("active"))?;
            expect_field(data, "version", &json!(1))?;
            let detail = admin.get(&format!("{PARTIES}/{id}"))?;
            expect_field(&detail["current_revision"], "id", &data["current_revision_id"])?;
            expect_field(&detail["current_revision"], "legal_name", &json!(PARTY_NAME))?;
            expect_field(&detail["current_revision"], "change_reason", &json!("新建"))
        },
        "TC_690" => {
            let previous = create_party(&admin, PARTY_NO)?;
            let response = admin.case(case, &[("existing_party_no", PARTY_NO)], &[])?;
            error(&response, "CONFLICT", None)?;
            message_contains(&response, "编号")?;
            let saved = admin.get(&format!("{PARTIES}?keyword={PARTY_NO}"))?;
            expect_field(one(&saved, 20)?, "id", &previous["id"])
        },
        "TC_691" | "TC_692" => {
            let response = admin.case(case, &[("new_party_no", PARTY_NO)], &[])?;
            let (code, field) = if case.id == "TC_691" {
                ("INVALID_REQUEST", "legal_name")
            } else {
                ("REQUEST_FIELD_INVALID", "party_kind")
            };
            error(&response, code, Some(field))?;
            empty(&admin.get(&format!("{PARTIES}?keyword={PARTY_NO}"))?)
        },
        "TC_694" => {
            error(&admin.case(case, &[("missing_party_id", ABSENT_FIXTURE_ID)], &[])?, "NOT_FOUND", None)
        },
        "TC_693" | "TC_695" | "TC_696" | "TC_698" | "TC_700" | "TC_701" => verify_revision(case, &admin),
        "TC_726" => {
            error(&admin.case(case, &[("missing_party_id", ABSENT_FIXTURE_ID)], &[])?, "NOT_FOUND", None)
        },
        "TC_727" => {
            let previous = create_party(&admin, PARTY_NO)?;
            let id = text(&previous, "id")?;
            error(&admin.case(case, &[("party_id", id)], &[])?, "REQUEST_FIELD_INVALID", Some("valid_from"))?;
            empty(&admin.get(&format!("{PARTIES}/{id}/addresses"))?)
        },
        "TC_728" => {
            let previous = create_party(&admin, PARTY_NO)?;
            let id = text(&previous, "id")?;
            let path = format!("{PARTIES}/{id}/bank-accounts");
            let original = admin.send("POST", &path, &bank_account())?;
            let response =
                admin.case(case, &[("party_id", id), ("existing_bank_account_no", BANK_NO)], &[])?;
            error(&response, "CONFLICT", None)?;
            message_contains(&response, "编号")?;
            expect_field(one(&admin.get(&path)?, 20)?, "id", &original["id"])
        },
        "TC_729" => error(
            &admin.case(case, &[("missing_party_tax_profile_id", ABSENT_FIXTURE_ID)], &[])?,
            "NOT_FOUND",
            None,
        ),
        _ => verify_party_details(case, &admin),
    }
}

fn verify_filtered_order(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let second = create_party(admin, "IT-TEST-PARTY-B")?;
    let first = create_party(admin, "IT-TEST-PARTY-A")?;
    create_party(admin, "IT-OUTSIDE-FILTER")?;
    admin.send("POST", PARTIES, &json!({
        "party_no": "IT-TEST-PARTY-C", "legal_name": "Disabled party fixture", "change_reason": "Fixture", "status": "disabled"
    }))?;
    let response = admin.case(case, &[("party_keyword", PARTY_NO)], &[])?;
    expect_field(&response["data"], "total", &json!(2))?;
    match page(&response["data"], 1, 10)? {
        [a, b] => {
            expect_field(a, "id", &first["id"])?;
            expect_field(b, "id", &second["id"])?;
            for item in [a, b] {
                expect_field(item, "party_kind", &json!("enterprise"))?;
                expect_field(item, "status", &json!("active"))?;
            }
            Ok(())
        },
        other => Err(format!("expected the two matching parties in order, received {other:?}").into()),
    }
}

fn assert_sort_error(response: &Value) -> Result<()> {
    error(response, "INVALID_REQUEST", None)?;
    message_contains(response, "排序")
}

fn verify_revision(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let mut previous = create_party(admin, PARTY_NO)?;
    let id = text(&previous, "id")?.to_owned();
    let path = format!("{PARTIES}/{id}");
    let first_detail = admin.get(&path)?;
    let old_name = &first_detail["current_revision"]["legal_name"];
    if matches!(case.id.as_str(), "TC_696" | "TC_700") {
        previous = admin.send("PUT", &path, &json!({
            "version": previous["version"], "legal_name": "集成测试已登记更名", "change_reason": "已登记修改"
        }))?;
    }
    let revisions_path = format!("{path}/revisions?sort_by=revision_no&sort_dir=asc&page=1&page_size=10");
    let prior_revisions = admin.get(&revisions_path)?;
    let response = admin.case(case, &[("party_id", &id)], &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_693" => {
            expect_field(data, "id", &previous["id"])?;
            expect_field(&data["current_revision"], "id", &data["current_revision_id"])?;
            expect_field(&data["current_revision"], "legal_name", &json!(format!("{PARTY_NO} 测试主体")))
        },
        "TC_695" => {
            changed(&previous, data)?;
            if text(data, "current_revision_id")? == text(&previous, "current_revision_id")? {
                return Err("party revision ID did not change after update".into());
            }
            let revisions = admin.get(&revisions_path)?;
            verify_two_revisions(&revisions, old_name, "集成测试往来主体已更名", "更名")
        },
        "TC_696" => {
            error(&response, "CONFLICT", None)?;
            let after = admin.get(&path)?;
            expect_field(&after, "version", &previous["version"])?;
            expect_field(&after, "current_revision_id", &previous["current_revision_id"])?;
            if admin.get(&revisions_path)? != prior_revisions {
                return Err("conflicting party update changed the revision history".into());
            }
            Ok(())
        },
        "TC_698" => {
            expect_field(&response, "data", &Value::Null)?;
            error(&admin.request("GET", &path, None, 404)?, "NOT_FOUND", None)?;
            empty(&admin.get(&format!("{PARTIES}?keyword={PARTY_NO}"))?)
        },
        "TC_700" => verify_two_revisions(data, old_name, "集成测试已登记更名", "已登记修改"),
        "TC_701" => assert_sort_error(&response),
        _ => unreachable!(),
    }
}

fn verify_two_revisions(data: &Value, old_name: &Value, name: &str, reason: &str) -> Result<()> {
    expect_field(data, "total", &json!(2))?;
    let [old, new] = page(data, 1, 10)? else {
        return Err(format!("expected two party revisions in {data}").into());
    };
    expect_field(old, "revision_no", &json!(1))?;
    expect_field(old, "legal_name", old_name)?;
    expect_field(old, "change_reason", &json!("集成测试新建"))?;
    expect_field(new, "revision_no", &json!(2))?;
    expect_field(new, "legal_name", &json!(name))?;
    expect_field(new, "change_reason", &json!(reason))
}

struct PartyDetail {
    segment: &'static str,
    id_var: &'static str,
    required: &'static str,
    visible_field: &'static str,
    visible_value: &'static str,
    sensitive_value: Option<&'static str>,
    create: Value,
}

fn bank_account() -> Value {
    json!({
        "bank_account_no": BANK_NO, "account_name": "集成测试账户", "bank_name": "集成测试银行",
        "account_number": "99900001234", "valid_from": "2025-01-01", "is_default": true,
    })
}

fn detail_fixture(number: u16) -> PartyDetail {
    match number {
        702..=707 => PartyDetail {
            segment: "contacts",
            id_var: "party_contact_id",
            required: "contact_name",
            visible_field: "mobile_masked",
            visible_value: "****1234",
            sensitive_value: Some("13800001234"),
            create: json!({"contact_name": "集成测试联系人", "mobile": "13800001234", "valid_from": "2025-01-01", "is_default": true}),
        },
        708..=713 => PartyDetail {
            segment: "addresses",
            id_var: "party_address_id",
            required: "address",
            visible_field: "address_type",
            visible_value: "fulfillment",
            sensitive_value: Some("集成测试地址一号"),
            create: json!({"address_type": "fulfillment", "address": "集成测试地址一号", "valid_from": "2025-01-01", "is_default": true}),
        },
        714..=719 => PartyDetail {
            segment: "tax-profiles",
            id_var: "party_tax_profile_id",
            required: "tax_no",
            visible_field: "tax_no",
            visible_value: "TESTTAX012345",
            sensitive_value: None,
            create: json!({"tax_no": "testtax012345", "valid_from": "2025-01-01", "is_default": true}),
        },
        720..=725 => PartyDetail {
            segment: "bank-accounts",
            id_var: "party_bank_account_id",
            required: "account_number",
            visible_field: "account_number_masked",
            visible_value: "****1234",
            sensitive_value: Some("99900001234"),
            create: bank_account(),
        },
        _ => unreachable!(),
    }
}

fn verify_party_details(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let case_number: u16 = case.id.trim_start_matches("TC_").parse()?;
    let fixture = detail_fixture(case_number);
    let party = create_party(admin, PARTY_NO)?;
    let party_id = text(&party, "id")?;
    let list_path = format!("{PARTIES}/{party_id}/{}", fixture.segment);
    let mut vars = vec![("party_id", party_id), ("new_bank_account_no", BANK_NO)];

    let action = (case_number - 702) % 6;
    if action == 1 || action == 3 {
        let field = if action == 1 { "page_size" } else { fixture.required };
        error(&admin.case(case, &vars, &[])?, "INVALID_REQUEST", Some(field))?;
        return empty(&admin.get(&list_path)?);
    }
    if action == 2 {
        let response = admin.case(case, &vars, &[])?;
        let detail = &response["data"];
        verify_visible(&fixture, detail, party_id)?;
        let readback = admin.get(&list_path)?;
        return expect_field(one(&readback, 20)?, "id", &detail["id"]);
    }
    let mut existing = admin.send("POST", &list_path, &fixture.create)?;
    if action == 0 {
        let response = admin.case(case, &vars, &[])?;
        let detail = one(&response["data"], 10)?;
        expect_field(detail, "id", &existing["id"])?;
        return verify_visible(&fixture, detail, party_id);
    }
    let detail_id = text(&existing, "id")?.to_owned();
    vars.push((fixture.id_var, &detail_id));
    if action == 5 {
        let path = format!("/admin/party-{}/{}", fixture.segment, detail_id);
        existing = admin.send("PUT", &path, &json!({"version": existing["version"], "is_default": false}))?;
    }
    let response = admin.case(case, &vars, &[])?;
    let readback = admin.get(&list_path)?;
    let saved = one(&readback, 20)?;
    if action == 4 {
        let data = &response["data"];
        expect_field(data, "status", &json!("disabled"))?;
        expect_field(data, "is_default", &json!(false))?;
        changed(&existing, data)?;
        expect_field(saved, "status", &data["status"])?;
        expect_field(saved, "version", &data["version"])
    } else {
        error(&response, "CONFLICT", None)?;
        expect_field(saved, "status", &existing["status"])?;
        expect_field(saved, "is_default", &existing["is_default"])?;
        expect_field(saved, "version", &existing["version"])
    }
}

fn verify_visible(fixture: &PartyDetail, data: &Value, party_id: &str) -> Result<()> {
    text(data, "id")?;
    expect_field(data, "party_id", &json!(party_id))?;
    expect_field(data, "status", &json!("active"))?;
    expect_field(data, "is_default", &json!(true))?;
    expect_field(data, fixture.visible_field, &json!(fixture.visible_value))?;
    if let Some(secret) = fixture.sensitive_value
        && data.to_string().contains(secret)
    {
        return Err(format!("{} response returned a plaintext fixture value", fixture.segment).into());
    }
    Ok(())
}
