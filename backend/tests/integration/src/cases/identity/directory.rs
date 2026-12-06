use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let (id, role) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
    let sales = format!("/admin/person-query-qualifications/sales/{id}");
    let procurement = format!("/admin/person-query-qualifications/procurement/{id}");
    let vars = [
        ("sales_account_id", id.as_str()),
        ("terminated_sales_account_id", id.as_str()),
        ("procurement_account_id", id.as_str()),
        ("unqualified_account_id", id.as_str()),
        ("business_account_id", id.as_str()),
        ("sales_login", TEST_ACCOUNT),
        ("business_login", TEST_ACCOUNT),
        ("missing_account_id", ABSENT_FIXTURE_ID),
    ];
    match case.id.as_str() {
        "TC_013" | "TC_016" | "TC_017" | "TC_018" | "TC_1583" | "TC_1585" => {
            let path = if case.id == "TC_018" { &procurement } else { &sales };
            let category = if case.id == "TC_018" { "procurement" } else { "sales" };
            if case.id != "TC_016" {
                assert_qualification(&grant(session, &admin, path)?, &id, category, "active", 1)?;
            }
            let before = if matches!(case.id.as_str(), "TC_018" | "TC_1583") {
                put_qualification(session, &admin, path, "terminated", Some(1))?
            } else {
                get_data(session, &admin, path)?
            };
            if case.id == "TC_018" {
                // Keep a live qualification at version 3 so the request would be legal at the current version.
                put_qualification(session, &admin, path, "active", Some(2))?;
            }
            let body = exercise(case, session, Some(&admin), &vars)?;
            match case.id.as_str() {
                "TC_013" | "TC_016" => {
                    ok(&body)?;
                    assert_qualification(&body["data"], &id, category, "active", 1)?;
                    if case.id == "TC_016" {
                        let selected =
                            get_data(session, &admin, &format!("/admin/salespeople/selected?ids={id}"))?;
                        ensure(
                            array(&selected, "items")?.len() == 1,
                            "new qualification is absent from the directory",
                        )?;
                        find(array(&selected, "items")?, "id", &id)?;
                    }
                    Ok(())
                },
                "TC_017" => {
                    ok(&body)?;
                    assert_qualification(&body["data"], &id, category, "terminated", 2)?;
                    let selected =
                        get_data(session, &admin, &format!("/admin/salespeople/selected?ids={id}"))?;
                    expect_field(&selected, "items", &json!([]))
                },
                "TC_018" => {
                    failed(&body, "CONFLICT")?;
                    let stored = get_data(session, &admin, path)?;
                    assert_qualification(&stored, &id, category, "active", 3)
                },
                "TC_1583" => {
                    ok(&body)?;
                    assert_qualification(&before, &id, category, "terminated", 2)?;
                    assert_qualification(&body["data"], &id, category, "active", 3)?;
                    expect_field(&body["data"], "terminated_at", &Value::Null)
                },
                "TC_1585" => {
                    failed(&body, "INVALID_REQUEST")?;
                    expect_field(&get_data(session, &admin, path)?, "status", &before["status"])?;
                    expect_field(&get_data(session, &admin, path)?, "version", &before["version"])
                },
                _ => unreachable!(),
            }
        },
        "TC_014" | "TC_1584" => {
            let body = exercise(case, session, Some(&admin), &vars)?;
            if case.id == "TC_1584" {
                failed(&body, "CONFLICT")?;
                ensure(
                    get_data(session, &admin, &procurement)?.is_null(),
                    "termination created a missing qualification",
                )?;
            } else {
                ok(&body)?;
            }
            expect_field(&body, "data", &Value::Null)
        },
        "TC_019" | "TC_021" | "TC_025" | "TC_027" | "TC_029" | "TC_1589" | "TC_1591" => {
            match case.id.as_str() {
                "TC_019" | "TC_021" => {
                    grant(session, &admin, &sales)?;
                },
                "TC_025" => {
                    grant(session, &admin, &procurement)?;
                },
                "TC_1591" => {
                    grant(session, &admin, &sales)?;
                    put_qualification(session, &admin, &sales, "terminated", Some(1))?;
                },
                _ => {},
            }
            let body = exercise(case, session, Some(&admin), &vars)?;
            ok(&body)?;
            let page = &body["data"];
            if matches!(case.id.as_str(), "TC_1589" | "TC_1591") {
                if case.id == "TC_1591" {
                    let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
                    expect_field(
                        &get_data(session, &token, "/account/profile")?,
                        "role_ids",
                        &json!([role]),
                    )?;
                }
                return expect_field(page, "items", &json!([]));
            }
            let [item] = array(page, "items")? else {
                return Err("expected exactly one matching directory item".into());
            };
            expect_field(item, "id", &json!(id))?;
            expect_field(item, "account", &json!(TEST_ACCOUNT))?;
            expect_field(item, "status", &json!("active"))?;
            ensure(item.get("org_label").is_some(), "directory omitted organization label")?;
            ensure(
                item.as_object().is_some_and(|object| {
                    object.keys().all(|key| !key.contains("secret") && !key.contains("password"))
                }),
                "directory exposed credentials",
            )?;
            if matches!(case.id.as_str(), "TC_019" | "TC_027") {
                expect_field(page, "page", &json!(1))?;
                expect_field(page, "page_size", &json!(10))?;
                expect_field(page, "total", &json!(1))?;
                text(page, "scope_version")?;
            }
            Ok(())
        },
        _ => Err(format!("unknown personnel directory scenario {}", case.id).into()),
    }
}

fn grant(session: &TestSession, admin: &str, path: &str) -> Result<Value> {
    put_qualification(session, admin, path, "active", None)
}

fn put_qualification(
    session: &TestSession,
    admin: &str,
    path: &str,
    status: &str,
    version: Option<u64>,
) -> Result<Value> {
    let result = session.request(
        "PUT",
        path,
        Some(admin),
        Some(&json!({
            "status":status,"version":version,"reason":"集成测试构造资格",
        })),
        200,
    )?;
    ok(&result)?;
    Ok(result["data"].clone())
}

fn assert_qualification(row: &Value, id: &str, category: &str, status: &str, version: u64) -> Result<()> {
    expect_field(row, "account_id", &json!(id))?;
    expect_field(row, "category", &json!(category))?;
    expect_field(row, "status", &json!(status))?;
    expect_field(row, "version", &json!(version))
}

pub(super) fn organization_pages(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    let inside =
        organization::create_unit(session, &root, "it-dir-inside", "目录测试已授权部门", "department", None)?;
    let outside =
        organization::create_unit(session, &root, "it-dir-outside", "目录测试对照部门", "department", None)?;
    let inside_id = text(&inside, "id")?;
    let outside_id = text(&outside, "id")?;
    let assigned = |login: &str, group: &str, permissions: &[&str]| -> Result<String> {
        let (id, _) = provision(session, &root, login, TEST_PASSWORD, permissions, &[])?;
        organization::change(
            session,
            &root,
            &format!("it-dir-place-{login}"),
            "测试目录查询组织范围",
            json!({
                "operation":"transfer_member", "user_id":id,"org_unit_id":group,
            }),
        )?;
        Ok(id)
    };
    let selected = assigned("it-dir-selected", inside_id, &[])?;
    let different_department = assigned("it-dir-outside-person", outside_id, &[])?;
    if case.id == "TC_023" {
        assigned("it-dir-unqualified", inside_id, &[])?;
        for id in [&selected, &different_department] {
            grant(session, &root, &format!("/admin/person-query-qualifications/procurement/{id}"))?;
        }
        let body = exercise(case, session, Some(&root), &[("organization_id", inside_id)])?;
        ok(&body)?;
        let page = &body["data"];
        expect_field(page, "total", &json!(1))?;
        expect_field(page, "page", &json!(1))?;
        expect_field(page, "page_size", &json!(10))?;
        text(page, "scope_version")?;
        let [record] = array(page, "items")? else {
            return Err("expected one qualified person in the requested department".into());
        };
        return expect_field(record, "id", &json!(selected));
    }
    if case.id == "TC_1590" {
        let manager = assigned(TEST_ACCOUNT, inside_id, &["business_person:list"])?;
        let path = format!("/admin/person-data-scopes/{manager}");
        let config = get_data(session, &root, &path)?;
        ok(&session.request("PUT", &path, Some(&root), Some(&json!({
            "resource":"business_person", "actions":["list"], "expected_policy_version":config["policy_version"],
            "grants":[{"actions":["list"],"terms":[{"scope_type":"organization","target_dimension":"internal_org",
                "target_mode":"explicit","scope_targets":[inside_id],"include_descendants":true}]}],
        })), 200)?)?;
        let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
        let directory = get_data(session, &token, "/admin/business-people?page_size=50")?;
        find(array(&directory, "items")?, "id", &selected)?;
        ensure(
            array(&directory, "items")?.iter().all(|item| item["id"] != different_department),
            "test account can read the comparison department",
        )?;
        let response =
            exercise(case, session, Some(&token), &[("out_of_scope_organization_id", outside_id)])?;
        ok(&response)?;
        expect_field(&response["data"], "total", &json!(0))?;
        return expect_field(&response["data"], "items", &json!([]));
    }
    let qualification = |id: &str| format!("/admin/person-query-qualifications/sales/{id}");
    for id in [&selected, &different_department] {
        grant(session, &root, &qualification(id))?;
    }
    let first = get_data(session, &root, "/admin/salespeople?page=1&page_size=1")?;
    expect_field(&first, "total", &json!(2))?;
    let [first_item] = array(&first, "items")? else {
        return Err("expected exactly one first-page salesperson".into());
    };
    let scope = text(&first, "scope_version")?;
    if case.id == "TC_1587" {
        put_qualification(session, &root, &qualification(&different_department), "terminated", Some(1))?;
        let next = get_data(session, &root, "/admin/salespeople?page=1&page_size=1")?;
        ensure(
            next["scope_version"] != scope,
            "terminating the qualified comparison user did not advance the directory scope",
        )?;
    }
    let response = exercise(
        case,
        session,
        Some(&root),
        &[("sales_directory_version", scope), ("old_sales_directory_version", scope)],
    )?;
    if case.id == "TC_1587" {
        failed(&response, "DATA_SCOPE_CHANGED")?;
        return expect_field(&response, "data", &Value::Null);
    }
    ok(&response)?;
    let second = &response["data"];
    expect_field(second, "page", &json!(2))?;
    expect_field(second, "scope_version", &json!(scope))?;
    let [second_item] = array(second, "items")? else {
        return Err("expected exactly one second-page salesperson".into());
    };
    ensure(first_item["id"] != second_item["id"], "sales directory pages overlap")?;
    for id in [&selected, &different_department] {
        ensure(
            [first_item, second_item].iter().any(|item| item["id"] == *id),
            "qualified salesperson absent from both pages",
        )?;
    }
    Ok(())
}
