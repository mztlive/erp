use serde_json::{Value, json};

use super::{Admin, changed, empty, error, message_contains, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const PROFILES: &str = "/admin/customer-profiles";
const COMMANDS: &str = "/admin/customer-profile-commands";
const CUSTOMERS: &str = "/admin/customers";
const OPTIONS: &str = "/admin/customer-options?page=1&page_size=10";
const KEY: &str = "integration-profile-create";
const LEGAL_NAME: &str = "集成测试客户主体";
const MOBILE: &str = "13800001234";
const DEPARTMENT: &str = "主数据集成测试部门";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    if matches!(case.id.as_str(), "TC_422" | "TC_2092" | "TC_2093" | "TC_2100" | "TC_2103" | "TC_2104") {
        return verify_customer_visibility(case, &admin);
    }
    if matches!(case.id.as_str(), "TC_436" | "TC_437" | "TC_2105" | "TC_2106") {
        return verify_assignment(case, &admin);
    }
    if matches!(case.id.as_str(), "TC_417" | "TC_420" | "TC_2095" | "TC_2098" | "TC_2101") {
        return verify_directory_scope(case, &admin);
    }
    if matches!(
        case.id.as_str(),
        "TC_405"
            | "TC_406"
            | "TC_408"
            | "TC_411"
            | "TC_412"
            | "TC_413"
            | "TC_414"
            | "TC_415"
            | "TC_424"
            | "TC_426"
            | "TC_427"
            | "TC_429"
            | "TC_434"
            | "TC_2089"
            | "TC_2090"
            | "TC_2091"
            | "TC_2094"
            | "TC_2097"
    ) {
        enroll_admin(&admin)?;
    }
    match case.id.as_str() {
        "TC_405" | "TC_406" | "TC_408" | "TC_411" | "TC_412" | "TC_413" | "TC_414" | "TC_2089" => {
            verify_profile(case, &admin)
        },
        "TC_415" | "TC_2090" | "TC_2091" => verify_sensitive(case, &admin),
        "TC_407" | "TC_416" | "TC_425" | "TC_428" | "TC_431" | "TC_438" => {
            let field = match case.id.as_str() {
                "TC_416" => "reveal_token",
                "TC_425" => "party_id",
                "TC_428" => "version",
                "TC_431" => "request_id",
                "TC_438" => "action",
                _ => "idempotency_key",
            };
            error(
                &admin.case(
                    case,
                    &[
                        ("customer_no", "IT-CUSTOMER"),
                        ("customer_id", ABSENT_FIXTURE_ID),
                        ("target_sales_user_id", ABSENT_FIXTURE_ID),
                    ],
                    &[],
                )?,
                "REQUEST_FIELD_INVALID",
                Some(field),
            )
        },
        "TC_418" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, "查询")
        },
        "TC_419" | "TC_421" | "TC_423" | "TC_433" | "TC_435" | "TC_2096" => error(
            &admin.case(
                case,
                &[("customer_import_job_id", ABSENT_FIXTURE_ID), ("customer_id", ABSENT_FIXTURE_ID)],
                &[],
            )?,
            "QUERY_INVALID",
            None,
        ),
        "TC_2094" | "TC_2097" => {
            create_profile(&admin, false)?;
            let response = admin.case(case, &[("unmatched_customer_keyword", "IT-NO-SUCH-CUSTOMER")], &[])?;
            empty(&response["data"])
        },
        "TC_424" | "TC_426" | "TC_427" | "TC_429" | "TC_434" => verify_account(case, &admin),
        _ => Err(format!("unmapped customer scenario {}", case.id).into()),
    }
}

fn verify_customer_visibility(case: &Case, admin: &Admin<'_>) -> Result<()> {
    enroll_admin(admin)?;
    let original = create_profile(admin, false)?;
    let id = text(&original, "customer_id")?;
    let path = format!("{CUSTOMERS}/{id}");
    if matches!(case.id.as_str(), "TC_2092" | "TC_2093") {
        let owner_path = if case.id == "TC_2092" { &path } else { &format!("{PROFILES}/{id}") };
        expect_field(&admin.get(owner_path)?, "id", &original["customer_id"])?;
        let viewer = admin.with_permissions(&["customer:detail"])?;
        enroll_test_account(admin, &viewer)?;
        let response = viewer.case(case, &[("customer_id", id)], &[])?;
        error(&response, "NOT_FOUND", None)?;
        expect_field(&response, "data", &Value::Null)?;
        return message_contains(&response, "不存在");
    }
    if case.id == "TC_2104" {
        let first = admin.get(&path)?;
        let disabled =
            admin.send("PUT", &path, &json!({"version": first["version"], "status": "disabled"}))?;
        let active =
            admin.send("PUT", &path, &json!({"version": disabled["version"], "status": "active"}))?;
        changed(&disabled, &active)?;
        let response =
            admin.case(case, &[("customer_id", id)], &[("stale_version", number(&first, "version")?)])?;
        error(&response, "CONFLICT", None)?;
        let saved = admin.get(&path)?;
        expect_field(&saved, "version", &active["version"])?;
        return expect_field(&saved, "status", &json!("active"));
    }
    let initial = admin.get(OPTIONS)?;
    expect_field(one(&initial, 10)?, "id", &original["customer_id"])?;
    if case.id == "TC_2100" {
        let response = admin.case(case, &[("unmatched_customer_keyword", "IT-NO-MATCH-OPTION")], &[])?;
        page(&response["data"], 1, 10)?;
        return empty(&response["data"]);
    }
    let disabled = admin.send(
        "POST",
        PROFILES,
        &json!({
            "idempotency_key": "integration-profile-disabled", "legal_name": "IT-CUSTOMER-OPTION-DISABLED",
            "effective_from": "2026-01-01", "change_reason": "选项测试档案"
        }),
    )?;
    let disabled_path = format!("{CUSTOMERS}/{}", text(&disabled, "customer_id")?);
    let matching = admin.get(&format!("{OPTIONS}&keyword=IT-CUSTOMER-OPTION-DISABLED"))?;
    expect_field(one(&matching, 10)?, "id", &disabled["customer_id"])?;
    let before = admin.get(&disabled_path)?;
    admin.send("PUT", &disabled_path, &json!({"version": before["version"], "status": "disabled"}))?;
    let response = admin.case(case, &[("disabled_customer_keyword", "IT-CUSTOMER-OPTION-DISABLED")], &[])?;
    let data = &response["data"];
    if case.id == "TC_2103" {
        empty(data)
    } else {
        expect_field(one(data, 10)?, "id", &original["customer_id"])
    }
}

fn verify_assignment(case: &Case, admin: &Admin<'_>) -> Result<()> {
    enroll_admin(admin)?;
    let account = admin.with_permissions(&["customer:detail"])?;
    enroll_test_account(admin, &account)?;
    let user = account.get("/account/profile")?;
    let customer = create_profile(admin, false)?;
    let id = text(&customer, "customer_id")?;
    let path = format!("{CUSTOMERS}/{id}/assignments");
    let initial = admin.get(&path)?;
    let original = one(&initial, 20)?;
    if case.id == "TC_2105" {
        let response = admin.case(
            case,
            &[("customer_id", id), ("target_sales_user_id", text(&user, "userid")?)],
            &[],
        )?;
        error(&response, "INVALID_REQUEST", None)?;
        message_contains(&response, "生效开始日期")?;
        if admin.get(&path)? != initial {
            return Err("invalid assignment changed the customer's ownership".into());
        }
        return Ok(());
    }
    if case.id != "TC_436" {
        admin.send(
            "POST",
            &path,
            &json!({
                "action": "assign", "user_id": user["userid"], "assignment_role": "OWNER",
                "valid_from": "2026-01-01", "change_reason": "预置接任负责销售"
            }),
        )?;
    }
    if case.id == "TC_2106" {
        let updated = admin.send(
            "POST",
            &path,
            &json!({
                "action": "end", "assignment_id": original["id"], "version": original["version"],
                "valid_to": "2026-11-30", "change_reason": "先完成有效版本更新"
            }),
        )?;
        let Some([saved]) = updated.as_array().map(Vec::as_slice) else {
            return Err(format!("expected updated assignment in {updated}").into());
        };
        changed(original, saved)?;
        let response = admin.case(
            case,
            &[("customer_id", id), ("assignment_id", text(original, "id")?)],
            &[("stale_version", number(original, "version")?)],
        )?;
        error(&response, "CONFLICT", None)?;
        let current = admin.get(&path)?;
        let row = page(&current, 1, 20)?
            .iter()
            .find(|row| row["id"] == original["id"])
            .ok_or("updated assignment was not retained in history")?;
        expect_field(row, "version", &saved["version"])?;
        return expect_field(row, "valid_to", &saved["valid_to"]);
    }
    let response = if case.id == "TC_436" {
        admin.case(case, &[("customer_id", id), ("target_sales_user_id", text(&user, "userid")?)], &[])?
    } else {
        admin.case(
            case,
            &[("customer_id", id), ("assignment_id", text(original, "id")?)],
            &[("assignment_version", number(original, "version")?)],
        )?
    };
    let Some([data]) = response["data"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected exactly one affected assignment: {response}").into());
    };
    let after = admin.get(&path)?;
    let saved = page(&after, 1, 20)?
        .iter()
        .find(|item| item["id"] == data["id"])
        .ok_or("assignment was missing from the persisted history")?;
    expect_field(saved, "customer_id", &customer["customer_id"])?;
    expect_field(saved, "assignment_role", &json!("OWNER"))?;
    if case.id == "TC_436" {
        expect_field(saved, "user_id", &user["userid"])?;
        expect_field(saved, "valid_from", &json!("2026-01-01"))?;
        expect_field(saved, "valid_to", &Value::Null)
    } else {
        expect_field(saved, "id", &original["id"])?;
        expect_field(saved, "valid_to", &json!("2026-12-31"))?;
        changed(original, saved)
    }
}

fn verify_directory_scope(case: &Case, admin: &Admin<'_>) -> Result<()> {
    enroll_admin(admin)?;
    let viewer = admin.with_permissions(&[
        "customer:create",
        "customer:list",
        "customer_scope:detail",
        "customer:detail",
    ])?;
    enroll_test_account(admin, &viewer)?;
    let profile = viewer.get("/account/profile")?;
    let user = text(&profile, "userid")?;
    let organizations = admin.get("/admin/org-units")?;
    let org = organizations["units"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == DEPARTMENT))
        .ok_or("missing fixture organization")?;
    let org = text(org, "id")?;
    let outside = create_profile(admin, false)?;
    let inside = viewer.send(
        "POST",
        PROFILES,
        &json!({
            "idempotency_key": "fixture-viewer-owned-customer", "legal_name": "可见授权集成客户",
            "effective_from": "2026-01-01", "change_reason": "授权筛选夹具"
        }),
    )?;
    let response = viewer.case(case, &[("sales_owner_user_id", user), ("business_org_unit_id", org)], &[])?;
    let data = &response["data"];
    let item = one(data, 10)?;
    expect_field(item, "id", &inside["customer_id"])?;
    expect_field(item, "owner_user_id", &profile["userid"])?;
    text(data, "scope_version")?;
    let admin_listing = admin.get(&format!("{CUSTOMERS}/all-authorized?page=1&page_size=10"))?;
    if !page(&admin_listing, 1, 10)?.iter().any(|row| row["id"] == outside["customer_id"]) {
        return Err("out-of-scope control customer was missing from the administrator view".into());
    }
    Ok(())
}

pub(super) fn enroll_admin(admin: &Admin<'_>) -> Result<()> {
    let account = admin.get("/account/profile")?;
    let org = admin.get("/admin/org-units")?;
    let response = admin.send("POST", "/admin/org-units/change", &json!({
        "expected_version": org["version"], "idempotency_key": "it-master-org-create", "reason": "主数据归属夹具",
            "change": {"operation": "create_unit", "name": DEPARTMENT, "kind": "department"}
    }))?;
    let created = response["after"]["units"]
        .as_array()
        .and_then(|units| units.iter().find(|unit| unit["name"] == DEPARTMENT))
        .ok_or("fixture department absent from the change receipt")?;
    admin.send("POST", "/admin/org-units/change", &json!({
        "expected_version": response["after"]["version"], "idempotency_key": "it-master-org-member", "reason": "主数据归属夹具",
        "change": {"operation": "transfer_member", "user_id": text(&account, "userid")?, "org_unit_id": text(created, "id")?}
    }))?;
    Ok(())
}

pub(super) fn enroll_test_account(admin: &Admin<'_>, account: &Admin<'_>) -> Result<()> {
    let org = admin.get("/admin/org-units")?;
    let department = org["units"]
        .as_array()
        .and_then(|units| units.iter().find(|unit| unit["name"] == DEPARTMENT))
        .ok_or("fixture department missing")?;
    let profile = account.get("/account/profile")?;
    let user = text(&profile, "userid")?;
    admin.send("POST", "/admin/org-units/change", &json!({
        "expected_version": org["version"], "idempotency_key": format!("it-master-org-member-{user}"), "reason": "测试操作员组织归属夹具",
        "change": {"operation": "transfer_member", "user_id": user, "org_unit_id": text(department, "id")?}
    }))?;
    Ok(())
}

pub(super) fn create_profile(admin: &Admin<'_>, with_contact: bool) -> Result<Value> {
    let mut fixture = json!({
        "idempotency_key": KEY, "legal_name": LEGAL_NAME,
        "effective_from": "2026-01-01", "change_reason": "集成测试业务变更",
    });
    if with_contact {
        fixture["contacts"] =
            json!([{"contact_name": "集成测试联系人", "mobile": MOBILE, "is_default": true}]);
    }
    admin.send("POST", PROFILES, &fixture)
}

fn verify_profile(case: &Case, admin: &Admin<'_>) -> Result<()> {
    if case.id == "TC_405" {
        let response = admin.case(case, &[("idempotency_key", KEY)], &[])?;
        let data = &response["data"];
        let id = text(data, "customer_id")?;
        text(data, "party_id")?;
        text(data, "revision_id")?;
        let saved = admin.get(&format!("{COMMANDS}/{KEY}"))?;
        if saved != *data {
            return Err("customer creation command query returned a different result".into());
        }
        return verify_detail(&admin.get(&format!("{PROFILES}/{id}"))?, data, LEGAL_NAME);
    }
    let original = create_profile(admin, false)?;
    let id = text(&original, "customer_id")?;
    let path = format!("{PROFILES}/{id}");
    let updating = matches!(case.id.as_str(), "TC_411" | "TC_412" | "TC_413");
    let key = if updating { "integration-profile-update" } else { KEY };
    let before = admin.get(&path)?;
    let response = admin.case(
        case,
        &[("idempotency_key", key), ("customer_id", id)],
        &[
            ("party_version", number(&original, "party_version")?),
            ("customer_version", number(&original, "customer_version")?),
        ],
    )?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_406" | "TC_414" => {
            if *data != original {
                return Err(format!("same customer command returned a different result: {data}").into());
            }
            let customer_list = admin.get(&format!("{CUSTOMERS}/all-authorized?page=1&page_size=20"))?;
            expect_field(one(&customer_list, 20)?, "id", &original["customer_id"])?;
            let saved = admin.get(&path)?;
            expect_field(&saved, "party_id", &original["party_id"])?;
            expect_field(&saved, "revisions", &before["revisions"])
        },
        "TC_408" => verify_detail(data, &original, LEGAL_NAME),
        "TC_411" => {
            expect_field(data, "customer_id", &original["customer_id"])?;
            expect_field(data, "party_id", &original["party_id"])?;
            for field in ["party_version", "customer_version"] {
                if number(data, field)? <= number(&original, field)? {
                    return Err(format!("{field} failed to advance after saving customer profile").into());
                }
            }
            verify_detail(&admin.get(&path)?, data, "集成测试客户主体修订")
        },
        "TC_412" | "TC_413" | "TC_2089" => {
            let (code, field) = if case.id == "TC_413" {
                ("REQUEST_FIELD_INVALID", Some("idempotency_key"))
            } else {
                ("CONFLICT", None)
            };
            error(&response, code, field)?;
            if admin.get(&path)? != before {
                return Err("rejected customer command changed the saved customer profile".into());
            }
            Ok(())
        },
        _ => unreachable!(),
    }
}

fn verify_detail(data: &Value, original: &Value, legal_name: &str) -> Result<()> {
    expect_field(data, "id", &original["customer_id"])?;
    expect_field(data, "party_id", &original["party_id"])?;
    expect_field(data, "party_version", &original["party_version"])?;
    expect_field(&data["current_revision"], "id", &original["revision_id"])?;
    expect_field(&data["current_revision"], "legal_name", &json!(legal_name))
}

fn verify_sensitive(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let created = create_profile(admin, true)?;
    let id = text(&created, "customer_id")?;
    let path = format!("{PROFILES}/{id}");
    let detail = if case.id == "TC_2090" {
        admin.case(case, &[("customer_id", id)], &[])?["data"].clone()
    } else {
        admin.get(&path)?
    };
    if detail.to_string().contains(MOBILE) {
        return Err("customer detail returned the unmasked fixture mobile".into());
    }
    let contact = detail["contacts"]
        .as_array()
        .and_then(|items| items.first())
        .ok_or("fixture customer contact missing")?;
    expect_field(contact, "mobile_masked", &json!("****1234"))?;
    let token = detail["sensitive_fields"]
        .as_array()
        .and_then(|items| items.iter().find(|field| field["record_id"] == contact["id"]))
        .ok_or("authorized fixture contact has no reveal entry")?;
    expect_field(token, "masked_value", &json!("****1234"))?;
    let vars = [("reveal_token", text(token, "reveal_token")?)];
    match case.id.as_str() {
        "TC_415" => expect_field(&admin.case(case, &vars, &[])?["data"], "value", &json!(MOBILE)),
        "TC_2090" => {
            number(token, "expires_at")?;
            Ok(())
        },
        "TC_2091" => {
            let limited = admin.with_permissions(&["customer:detail"])?;
            let denied = limited.case(case, &vars, &[])?;
            error(&denied, "PERMISSION_DENIED", None)?;
            expect_field(&denied, "data", &Value::Null)
        },
        _ => unreachable!(),
    }
}

fn create_customer(admin: &Admin<'_>, party_id: &str) -> Result<Value> {
    admin.send("POST", CUSTOMERS, &json!({
        "party_id": party_id, "customer_no": "IT-CUSTOMER", "valid_from": "2026-01-01", "change_reason": "集成测试业务变更",
    }))
}

fn verify_account(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let party = super::parties::create_party(admin, "IT-CUSTOMER-PARTY")?;
    let party_id = text(&party, "id")?;
    if case.id == "TC_424" {
        let response = admin.case(case, &[("party_id", party_id), ("customer_no", "IT-CUSTOMER")], &[])?;
        let data = &response["data"];
        expect_field(data, "party_id", &party["id"])?;
        expect_field(data, "customer_no", &json!("IT-CUSTOMER"))?;
        let id = text(data, "id")?;
        let detail = admin.get(&format!("{CUSTOMERS}/{id}"))?;
        expect_field(&detail, "party_id", &party["id"])?;
        let assignments = admin.get(&format!("{CUSTOMERS}/{id}/assignments"))?;
        let owner = one(&assignments, 20)?;
        expect_field(owner, "customer_id", &data["id"])?;
        return expect_field(owner, "valid_from", &json!("2026-01-01"));
    }
    let existing = create_customer(admin, party_id)?;
    let id = text(&existing, "id")?;
    let response =
        admin.case(case, &[("customer_id", id)], &[("record_version", number(&existing, "version")?)])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_426" => {
            expect_field(data, "id", &existing["id"])?;
            expect_field(data, "party_id", &party["id"])?;
            expect_field(data, "customer_no", &existing["customer_no"])
        },
        "TC_427" => {
            expect_field(data, "status", &json!("disabled"))?;
            changed(&existing, data)?;
            let readback = admin.get(&format!("{CUSTOMERS}/{id}"))?;
            expect_field(&readback, "status", &data["status"])?;
            expect_field(&readback, "version", &data["version"])
        },
        "TC_429" => {
            expect_field(&response, "data", &Value::Null)?;
            let options = admin.get("/admin/customer-options?page=1&page_size=20")?;
            if page(&options, 1, 20)?.iter().any(|item| item["id"] == existing["id"]) {
                return Err("deleted customer still appeared as a customer option".into());
            }
            Ok(())
        },
        "TC_434" => {
            page(data, 1, 10)?;
            Ok(())
        },
        _ => unreachable!(),
    }
}
