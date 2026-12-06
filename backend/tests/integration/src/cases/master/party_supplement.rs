use serde_json::{Value, json};

use super::parties::create_party;
use super::{Admin, changed, empty, error, message_contains, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::expect_field;

const PARTIES: &str = "/admin/parties";
const CODE: &str = "IT-PARTY-MAIN";
const OTHER_CODE: &str = "IT-PARTY-OTHER";
const CREDIT: &str = "91310115MA1K00000X";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    match case.id.as_str() {
        "TC_697" => company_boundary(case, &admin),
        "TC_699" | "TC_2478" | "TC_2486" | "TC_2497" => supplier_boundary(case, &admin),
        "TC_2468" | "TC_2469" | "TC_2470" | "TC_2471" | "TC_2472" => creation(case, &admin),
        "TC_2473" | "TC_2481" => permissions(case, &admin),
        "TC_2474" => historic_missing_revision(case, &admin),
        "TC_2475" | "TC_2476" | "TC_2477" => credit_revision(case, &admin),
        "TC_2479" => remove_twice(case, &admin),
        "TC_2480" => historic_name(case, &admin),
        "TC_2482" | "TC_2483" | "TC_2484" | "TC_2485" | "TC_2487" => contacts(case, &admin),
        "TC_2488" | "TC_2489" => addresses(case, &admin),
        "TC_2490" => historic_deleted_address(case, &admin),
        "TC_2491" | "TC_2492" => tax_profiles(case, &admin),
        "TC_2493" | "TC_2494" | "TC_2495" | "TC_2496" => bank_accounts(case, &admin),
        _ => Err(format!("unmapped party scenario {}", case.id).into()),
    }
}

fn historic_missing_revision(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let code = "IT-HISTORY-MISSING-REVISION";
    let original = create_party(admin, code)?;
    let id = text(&original, "id")?;
    text(&original, "current_revision_id")?;
    admin.session.change_master_history_fixture("clear_party_current_revision", id)?;
    let response = admin.case(case, &[("party_id", id)], &[])?;
    let data = &response["data"];
    expect_field(data, "id", &original["id"])?;
    expect_field(data, "party_no", &json!(code))?;
    expect_field(data, "current_revision_id", &Value::Null)?;
    expect_field(data, "current_revision", &Value::Null)
}

fn historic_deleted_address(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let party = create_party(admin, CODE)?;
    let path = format!("{}/addresses", party_path(&party)?);
    let retained = admin.send(
        "POST",
        &path,
        &json!({
            "address_type": "fulfillment", "address": "保留的默认地址",
            "valid_from": "2025-01-01", "is_default": true
        }),
    )?;
    let removed = admin.send("POST", &path, &json!({
        "address_type": "registered", "address": "历史已有地址", "contact_name": "IT-HISTORY-DELETED-ADDRESS",
        "valid_from": "2025-01-01", "is_default": false
    }))?;
    let id = text(&removed, "id")?;
    admin.session.change_master_history_fixture("soft_delete_party_address", id)?;
    expect_field(one(&admin.get(&path)?, 20)?, "id", &retained["id"])?;
    let response = admin.case(case, &[("deleted_party_address_id", id)], &[])?;
    error(&response, "NOT_FOUND", None)?;
    message_contains(&response, "地址不存在")?;
    unchanged(&retained, one(&admin.get(&path)?, 20)?, "rejected update changed the existing default address")
}

fn create(admin: &Admin<'_>, code: &str, legal_name: &str, credit: Option<&str>) -> Result<Value> {
    admin.send(
        "POST",
        PARTIES,
        &json!({
            "party_no": code, "legal_name": legal_name,
            "unified_credit_code": credit, "change_reason": "集成测试建档"
        }),
    )
}

fn party_path(party: &Value) -> Result<String> {
    Ok(format!("{PARTIES}/{}", text(party, "id")?))
}

fn revision_path(path: &str) -> String {
    format!("{path}/revisions?sort_by=revision_no&sort_dir=asc&page=1&page_size=10")
}

fn unchanged(before: &Value, after: &Value, reason: &str) -> Result<()> {
    if before == after {
        Ok(())
    } else {
        Err(format!("{reason}: expected {before}, observed {after}").into())
    }
}

fn successful_audits(admin: &Admin<'_>, action: &str, id: &str) -> Result<usize> {
    let records = admin.get(&format!("/admin/audit-logs?action={action}&success=true&page_size=100"))?;
    Ok(records["items"]
        .as_array()
        .ok_or("expected audit log items")?
        .iter()
        .filter(|entry| entry["action"] == action && entry["resource_id"] == id && entry["success"] == true)
        .count())
}

fn company_boundary(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let company = admin.send(
        "POST",
        "/admin/companies",
        &json!({"party_no": CODE, "legal_name": "集成测试我方公司", "status": "active"}),
    )?;
    let id = text(&company, "id")?;
    let path = format!("/admin/companies/{id}");
    let before = admin.get(&path)?;
    let response = admin.case(case, &[("company_id", id)], &[])?;
    error(&response, "BUSINESS_RULE_BLOCKED", None)?;
    message_contains(&response, "请在公司主体维护中修改公司资料")?;
    unchanged(&before, &admin.get(&path)?, "company data changed through the generic party endpoint")
}

fn supplier_boundary(case: &Case, admin: &Admin<'_>) -> Result<()> {
    super::customer::enroll_admin(admin)?;
    let company = admin.send(
        "POST",
        "/admin/companies",
        &json!({"party_no": "IT-PARTY-SUP-COMPANY", "legal_name": "通用档案测试结算主体", "status": "active"}),
    )?;
    let account = admin.get("/account/profile")?;
    let supplier = admin.send("POST", "/admin/supplier-profiles", &json!({
        "idempotency_key": "it-party-supplier-boundary", "party_no": "IT-SUP-REGISTRY-PARTY",
        "supplier_no": "IT-SUP-REGISTRY", "legal_name": "通用档案测试供应商",
        "settlement_mode": "monthly", "reconciliation_cycle": "monthly", "payment_term_snapshot": "PERIOD_MONTH_15",
        "invoice_type": "vat_special", "invoice_tax_rate": "0.13", "signing_entity_party_id": company["id"],
        "payment_entity_party_id": company["id"], "maintainer_user_id": account["userid"],
        "capability_codes": [], "qualifications": [],
        "bank_account": {"bank_name": "测试供应商开户行", "account_number": "99900001234"},
        "effective_from": "2026-01-01", "change_reason": "供应商主体测试建档"
    }))?;
    let supplier_path = format!("/admin/suppliers/{}", text(&supplier, "supplier_id")?);
    let supplier = admin.get(&supplier_path)?;
    let id = text(&supplier, "party_id")?;
    let path = format!("{PARTIES}/{id}");
    let before = admin.get(&path)?;
    match case.id.as_str() {
        "TC_699" | "TC_2478" => {
            let revisions = revision_path(&path);
            let original = admin.get(&revisions)?;
            let response = admin.case(case, &[("supplier_party_id", id)], &[])?;
            supplier_rejection(&response)?;
            unchanged(&before, &admin.get(&path)?, "generic command changed the supplier party")?;
            unchanged(&original, &admin.get(&revisions)?, "generic command changed supplier party history")
        },
        "TC_2486" => {
            expect_field(&supplier, "contacts", &json!([]))?;
            let response = admin.case(case, &[("supplier_party_id", id)], &[])?;
            supplier_rejection(&response)?;
            expect_field(&admin.get(&supplier_path)?, "contacts", &json!([]))
        },
        "TC_2497" => {
            let Some([account]) = supplier["bank_accounts"].as_array().map(Vec::as_slice) else {
                return Err(format!("expected one supplier bank fixture: {supplier}").into());
            };
            expect_field(account, "version", &json!(1))?;
            expect_field(account, "party_id", &supplier["party_id"])?;
            let response =
                admin.case(case, &[("supplier_party_bank_account_id", text(account, "id")?)], &[])?;
            supplier_rejection(&response)?;
            expect_field(&admin.get(&supplier_path)?, "bank_accounts", &supplier["bank_accounts"])
        },
        _ => unreachable!(),
    }
}

fn supplier_rejection(response: &Value) -> Result<()> {
    error(response, "BUSINESS_RULE_BLOCKED", None)?;
    message_contains(response, "供应商资料页面")
}

fn creation(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let original = match case.id.as_str() {
        "TC_2470" => Some(create(admin, OTHER_CODE, "已登记信用代码的主体", Some(CREDIT))?),
        "TC_2472" => Some(create(admin, OTHER_CODE, "已建档企业名称", None)?),
        _ => None,
    };
    let original_path = original.as_ref().map(party_path).transpose()?;
    let original_detail = original_path.as_ref().map(|path| admin.get(path)).transpose()?;
    let deleted = if case.id == "TC_2471" {
        let previous = create_party(admin, CODE)?;
        let path = party_path(&previous)?;
        let response = admin.request("DELETE", &path, None, 200)?;
        expect_field(&response, "data", &Value::Null)?;
        Some(path)
    } else {
        None
    };
    let response = admin.case(case, &[("new_party_no", CODE), ("deleted_party_no", CODE)], &[])?;
    let listing = admin.get(&format!("{PARTIES}?keyword={CODE}"))?;
    match case.id.as_str() {
        "TC_2468" => {
            let data = &response["data"];
            expect_field(data, "unified_credit_code", &json!(CREDIT))?;
            expect_field(one(&listing, 20)?, "unified_credit_code", &json!(CREDIT))?;
            let initial = admin.get(&revision_path(&party_path(data)?))?;
            let revision = one(&initial, 10)?;
            expect_field(revision, "id", &data["current_revision_id"])?;
            expect_field(revision, "revision_no", &json!(1))?;
            expect_field(revision, "legal_name", &json!("集成测试补充主体"))?;
            expect_field(revision, "change_reason", &json!("初始建档"))?;
            assert_audit_count(admin, "party.create", text(data, "id")?, 1)
        },
        "TC_2469" => {
            error(&response, "BUSINESS_RULE_BLOCKED", None)?;
            message_contains(&response, "18 位字母数字")?;
            empty(&listing)
        },
        "TC_2470" | "TC_2472" => {
            error(&response, "CONFLICT", None)?;
            let phrase = if case.id == "TC_2470" { "信用代码" } else { "复用" };
            message_contains(&response, phrase)?;
            empty(&listing)?;
            let path = original_path.ok_or("missing original party")?;
            let detail = original_detail.ok_or("missing original party detail")?;
            unchanged(&detail, &admin.get(&path)?, "duplicate creation altered the existing party")?;
            let revisions = admin.get(&revision_path(&path))?;
            expect_field(one(&revisions, 10)?, "id", &detail["current_revision_id"])
        },
        "TC_2471" => {
            error(&response, "CONFLICT", None)?;
            empty(&listing)?;
            let path = deleted.ok_or("missing deleted party")?;
            error(&admin.request("GET", &path, None, 404)?, "NOT_FOUND", None)
        },
        _ => unreachable!(),
    }
}

fn assert_audit_count(admin: &Admin<'_>, action: &str, id: &str, count: usize) -> Result<()> {
    let actual = successful_audits(admin, action, id)?;
    if actual != count {
        return Err(format!("expected {count} successful {action} audits for {id}, observed {actual}").into());
    }
    Ok(())
}

fn permissions(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let party = create_party(admin, CODE)?;
    let path = party_path(&party)?;
    let (granted, required) = if case.id == "TC_2473" {
        ("party:list", "party:detail")
    } else {
        ("party:detail", "party_revision:list")
    };
    let viewer = admin.with_permissions(&[granted])?;
    if granted == "party:list" {
        expect_field(one(&viewer.get(&format!("{PARTIES}?keyword={CODE}"))?, 20)?, "id", &party["id"])?;
    } else {
        expect_field(&viewer.get(&path)?, "id", &party["id"])?;
    }
    let response = viewer.case(case, &[("party_id", text(&party, "id")?)], &[])?;
    denied(&response, required)
}

fn denied(response: &Value, permission: &str) -> Result<()> {
    error(response, "PERMISSION_DENIED", None)?;
    expect_field(response, "requiredPermission", &json!(permission))?;
    expect_field(response, "data", &Value::Null)
}

fn credit_revision(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let collision = case.id == "TC_2477";
    if collision {
        create(admin, OTHER_CODE, "已登记信用代码的主体", Some(CREDIT))?;
    }
    let party = create(admin, CODE, "集成测试主体初始名称", (!collision).then_some(CREDIT))?;
    let path = party_path(&party)?;
    let revisions = revision_path(&path);
    let before_revisions = admin.get(&revisions)?;
    let response = admin.case(case, &[("party_id", text(&party, "id")?)], &[])?;
    let detail = admin.get(&path)?;
    let after_revisions = admin.get(&revisions)?;
    if collision {
        error(&response, "CONFLICT", None)?;
        expect_field(&detail, "version", &party["version"])?;
        expect_field(&detail, "current_revision_id", &party["current_revision_id"])?;
        return unchanged(&before_revisions, &after_revisions, "rejected revision changed history");
    }
    let expected_credit = if case.id == "TC_2475" { Value::Null } else { json!(CREDIT) };
    let data = &response["data"];
    expect_field(data, "unified_credit_code", &expected_credit)?;
    expect_field(&detail, "unified_credit_code", &expected_credit)?;
    changed(&party, data)?;
    expect_field(&after_revisions, "total", &json!(2))?;
    let [old, new] = page(&after_revisions, 1, 10)? else {
        return Err("the updated party must have exactly two revisions".into());
    };
    unchanged(one(&before_revisions, 10)?, old, "initial revision changed")?;
    expect_field(old, "id", &party["current_revision_id"])?;
    expect_field(new, "revision_no", &json!(2))?;
    expect_field(new, "id", &data["current_revision_id"])?;
    expect_field(new, "legal_name", &json!("集成测试主体新名称"))?;
    expect_field(&detail["current_revision"], "id", &new["id"])?;
    if old["id"] == new["id"] {
        return Err("party revisions must have distinct IDs".into());
    }
    Ok(())
}

fn remove_twice(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let party = create_party(admin, CODE)?;
    let id = text(&party, "id")?;
    let path = party_path(&party)?;
    admin.request("DELETE", &path, None, 200)?;
    let before = successful_audits(admin, "party.delete", id)?;
    error(&admin.case(case, &[("deleted_party_id", id)], &[])?, "NOT_FOUND", None)?;
    error(&admin.request("GET", &path, None, 404)?, "NOT_FOUND", None)?;
    assert_audit_count(admin, "party.delete", id, before)
}

fn historic_name(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let historic = "IT-Historic-Party";
    let first = create(admin, CODE, historic, None)?;
    let first_path = party_path(&first)?;
    admin.send(
        "PUT",
        &first_path,
        &json!({
            "version": first["version"], "legal_name": "第一主体现在名称", "change_reason": "更名"
        }),
    )?;
    let other = create(admin, OTHER_CODE, historic, None)?;
    let other_path = party_path(&other)?;
    admin.send(
        "PUT",
        &other_path,
        &json!({
            "version": other["version"], "legal_name": "第二主体现在名称", "change_reason": "更名"
        }),
    )?;
    let other = admin.get(&revision_path(&other_path))?;
    expect_field(&page(&other, 1, 10)?[0], "legal_name", &json!(historic))?;
    let response =
        admin.case(case, &[("party_id", text(&first, "id")?), ("historic_legal_name", historic)], &[])?;
    let item = one(&response["data"], 10)?;
    expect_field(item, "id", &first["current_revision_id"])?;
    expect_field(item, "legal_name", &json!(historic))
}

fn contact() -> Value {
    json!({
        "contact_name": "已有联系人", "mobile": "13800001234",
        "valid_from": "2025-01-01", "is_default": true
    })
}

fn listed<'a>(list: &'a Value, expected: &Value) -> Result<&'a Value> {
    page(list, 1, 20)?
        .iter()
        .find(|item| item["id"] == expected["id"])
        .ok_or_else(|| format!("expected record {} in {list}", expected["id"]).into())
}

fn replacement(admin: &Admin<'_>, path: &str, old: &Value, new: &Value) -> Result<()> {
    let records = admin.get(path)?;
    expect_field(&records, "total", &json!(2))?;
    let previous = listed(&records, old)?;
    expect_field(previous, "is_default", &json!(false))?;
    changed(old, previous)?;
    expect_field(listed(&records, new)?, "is_default", &json!(true))
}

fn contacts(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let party = create_party(admin, CODE)?;
    let id = text(&party, "id")?;
    let path = format!("{PARTIES}/{id}/contacts");
    let vars = [("party_id", id)];
    if case.id == "TC_2484" {
        let response = admin.case(case, &vars, &[])?;
        error(&response, "BUSINESS_RULE_BLOCKED", None)?;
        message_contains(&response, "邮箱格式")?;
        return empty(&admin.get(&path)?);
    }
    let previous = admin.send("POST", &path, &contact())?;
    if case.id == "TC_2482" {
        let other = create_party(admin, OTHER_CODE)?;
        let other_path = format!("{}/contacts", party_path(&other)?);
        let other_contact = admin.send("POST", &other_path, &contact())?;
        let response = admin.case(case, &vars, &[])?;
        let new = &response["data"];
        replacement(admin, &path, &previous, new)?;
        unchanged(
            &other_contact,
            one(&admin.get(&other_path)?, 20)?,
            "another party's default contact changed",
        )?;
        return assert_audit_count(admin, "party_contact.create", text(new, "id")?, 1);
    }
    let contact_id = text(&previous, "id")?;
    let response = if case.id == "TC_2487" {
        let viewer = admin.with_permissions(&["party_contact:list"])?;
        expect_field(one(&viewer.get(&path)?, 20)?, "id", &previous["id"])?;
        viewer.case(case, &[("party_contact_id", contact_id)], &[])?
    } else {
        admin.case(case, &[("party_id", id), ("party_contact_id", contact_id)], &[])?
    };
    if case.id == "TC_2487" {
        denied(&response, "party_contact:update")?;
    } else {
        error(&response, "BUSINESS_RULE_BLOCKED", None)?;
        if case.id == "TC_2483" {
            message_contains(&response, "手机号格式")?;
        }
    }
    unchanged(
        &previous,
        one(&admin.get(&path)?, 20)?,
        "rejected contact command changed the existing default",
    )
}

fn addresses(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let party = create_party(admin, CODE)?;
    let id = text(&party, "id")?;
    let path = format!("{PARTIES}/{id}/addresses");
    let street = "集成测试第一地址";
    let mut payload = json!({
        "address_type": "fulfillment", "address": street, "valid_from": "2025-01-01", "is_default": true
    });
    if case.id == "TC_2489" {
        payload["status"] = json!("disabled");
        payload["valid_to"] = json!("2025-03-01");
        payload["is_default"] = Value::Bool(false);
        let previous = admin.send("POST", &path, &payload)?;
        expect_field(&previous, "status", &json!("disabled"))?;
        let response = admin.case(case, &[("party_address_id", text(&previous, "id")?)], &[])?;
        let data = &response["data"];
        expect_field(data, "status", &json!("active"))?;
        expect_field(data, "valid_to", &json!("2099-01-01"))?;
        changed(&previous, data)?;
        if response.to_string().contains(street) {
            return Err("party address response exposed the plaintext street address".into());
        }
        return unchanged(data, one(&admin.get(&path)?, 20)?, "address readback differs from the update");
    }
    let previous = admin.send("POST", &path, &payload)?;
    let other = create_party(admin, OTHER_CODE)?;
    let other_path = format!("{}/addresses", party_path(&other)?);
    let other_address = admin.send("POST", &other_path, &payload)?;
    let response = admin.case(case, &[("party_id", id)], &[])?;
    let new = &response["data"];
    expect_field(new, "address_type", &json!("registered"))?;
    replacement(admin, &path, &previous, new)?;
    unchanged(&other_address, one(&admin.get(&other_path)?, 20)?, "another party's default address changed")
}

fn tax_profiles(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let party = create_party(admin, CODE)?;
    let id = text(&party, "id")?;
    let path = format!("{PARTIES}/{id}/tax-profiles");
    if case.id == "TC_2491" {
        let response = admin.case(case, &[("party_id", id)], &[])?;
        error(&response, "BUSINESS_RULE_BLOCKED", None)?;
        message_contains(&response, "税号只能包含字母和数字")?;
        return empty(&admin.get(&path)?);
    }
    let old = admin.send(
        "POST",
        &path,
        &json!({"tax_no": "ITDEFAULTTAX", "valid_from": "2025-01-01", "is_default": true}),
    )?;
    let candidate = admin.send(
        "POST",
        &path,
        &json!({"tax_no": "ITUPDATETAX", "valid_from": "2025-01-01", "is_default": false}),
    )?;
    let response = admin.case(case, &[("party_tax_profile_id", text(&candidate, "id")?)], &[])?;
    let new = &response["data"];
    expect_field(new, "id", &candidate["id"])?;
    expect_field(new, "is_default", &json!(true))?;
    replacement(admin, &path, &old, new)
}

fn bank_accounts(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let party = create_party(admin, CODE)?;
    let id = text(&party, "id")?;
    let path = format!("{PARTIES}/{id}/bank-accounts");
    let number = "IT-BANK-NEXT";
    if case.id == "TC_2493" || case.id == "TC_2494" {
        let response = admin.case(case, &[("party_id", id), ("new_bank_account_no", number)], &[])?;
        let listing = admin.get(&path)?;
        if case.id == "TC_2494" {
            error(&response, "BUSINESS_RULE_BLOCKED", None)?;
            message_contains(&response, "12 位数字")?;
            return empty(&listing);
        }
        for row in [&response["data"], one(&listing, 20)?] {
            expect_field(row, "bank_routing_number", &json!("000123456789"))?;
            expect_field(row, "account_number_masked", &json!("****1234"))?;
        }
        return Ok(());
    }
    let prior = admin.send(
        "POST", &path, &json!({
            "bank_account_no": "IT-BANK-ORIGINAL", "account_name": "集成测试旧账户", "bank_name": "集成测试银行",
            "account_number": "99900001234", "valid_from": "2025-01-01", "is_default": true
        }),
    )?;
    if case.id == "TC_2495" {
        let response = admin.case(case, &[("party_id", id), ("new_bank_account_no", number)], &[])?;
        error(&response, "CONFLICT", None)?;
        message_contains(&response, "银行账号已存在")?;
    } else {
        let other = create_party(admin, OTHER_CODE)?;
        let other_id = text(&other, "id")?;
        let response =
            admin.case(case, &[("other_party_id", other_id), ("new_bank_account_no", number)], &[])?;
        let data = &response["data"];
        expect_field(data, "party_id", &other["id"])?;
        expect_field(data, "bank_account_no", &json!(number))?;
        expect_field(data, "account_number_masked", &prior["account_number_masked"])?;
        let other_list = admin.get(&format!("{PARTIES}/{other_id}/bank-accounts"))?;
        expect_field(one(&other_list, 20)?, "id", &data["id"])?;
        if prior["id"] == data["id"] {
            return Err("bank accounts on different parties shared one record ID".into());
        }
    }
    unchanged(&prior, one(&admin.get(&path)?, 20)?, "original bank account changed")
}
