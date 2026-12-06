use serde_json::{Value, json};

use super::{Admin, changed, empty, error, message_contains, number, one, page, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const SOURCES: &str = "/admin/source-systems";
const MAPS: &str = "/admin/external-identity-maps";
const RUN: &str = "source-integration";
const SOURCE_CODE: &str = "IT-source-integration";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    if matches!(case.id.as_str(), "TC_3099" | "TC_3100" | "TC_3101" | "TC_3102" | "TC_3103") {
        return verify_permissions(case, &admin);
    }
    if case.url.starts_with(MAPS) {
        return verify_mapping(case, &admin);
    }
    verify_source(case, &admin)
}

pub(super) fn create_source(admin: &Admin<'_>, code: &str) -> Result<Value> {
    admin.send("POST", SOURCES, &json!({"code": code, "name": "集成测试来源", "system_type": "ERP"}))
}

fn by_code(admin: &Admin<'_>, code: &str) -> Result<Value> {
    let response = admin.get(&format!("{SOURCES}?code={code}"))?;
    Ok(one(&response, 20)?.clone())
}

fn verify_source(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let run = [("run_id", RUN)];
    match case.id.as_str() {
        "TC_1270" => {
            let matching = create_source(admin, SOURCE_CODE)?;
            create_source(admin, "IT-neighbor")?;
            let response = admin.case(case, &run, &[])?;
            expect_field(one(&response["data"], 10)?, "id", &matching["id"])
        },
        "TC_1271" => error(&admin.case(case, &[], &[])?, "INVALID_REQUEST", Some("page_size")),
        "TC_1272" | "TC_3087" => {
            let response = admin.case(case, &run, &[])?;
            let data = &response["data"];
            let (name, status) = if case.id == "TC_3087" {
                ("停用来源", "disabled")
            } else {
                ("集成测试来源", "active")
            };
            text(data, "id")?;
            expect_field(data, "code", &json!(SOURCE_CODE))?;
            expect_field(data, "name", &json!(name))?;
            expect_field(data, "status", &json!(status))?;
            expect_field(data, "system_type", &json!("ERP"))?;
            expect_field(data, "version", &json!(1))?;
            if by_code(admin, SOURCE_CODE)? != *data {
                return Err("independent source read did not match the created source".into());
            }
            Ok(())
        },
        "TC_1273" => {
            let original = create_source(admin, SOURCE_CODE)?;
            error(&admin.case(case, &run, &[])?, "CONFLICT", None)?;
            if by_code(admin, SOURCE_CODE)? != original {
                return Err("duplicate source changed the original source".into());
            }
            Ok(())
        },
        "TC_1274" => error(&admin.case(case, &[], &[])?, "INVALID_REQUEST", Some("code")),
        "TC_1275" | "TC_1276" | "TC_3090" | "TC_3091" => update_source(case, admin),
        "TC_1277" => error(
            &admin.case(case, &[("missing_source_system_id", ABSENT_FIXTURE_ID)], &[])?,
            "NOT_FOUND",
            None,
        ),
        "TC_3084" => {
            let first = create_source(admin, "IT-default-first")?;
            // created_at is recorded with second precision in the source registry.
            std::thread::sleep(std::time::Duration::from_secs(1));
            let second = create_source(admin, "IT-default-second")?;
            let response = admin.case(case, &[], &[])?;
            let items = page(&response["data"], 1, 20)?;
            let row = |source: &Value| items.iter().position(|item| item["id"] == source["id"]);
            match (row(&second), row(&first)) {
                (Some(newer), Some(older)) if newer < older => Ok(()),
                _ => Err(format!("expected the newer source ahead of the older source in {items:?}").into()),
            }
        },
        "TC_3085" => {
            create_source(admin, "IT-prefix-matching")?;
            empty(&admin.case(case, &[("unused_source_code", "IT-prefix")], &[])?["data"])
        },
        "TC_3086" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, "排序")
        },
        "TC_3088" => {
            let before = admin.get(SOURCES)?;
            let response = admin.case(case, &[], &[])?;
            error(&response, "BUSINESS_RULE_BLOCKED", None)?;
            message_contains(&response, "代码过长")?;
            expect_field(&admin.get(SOURCES)?, "total", &before["total"])
        },
        "TC_3089" => error(&admin.case(case, &run, &[])?, "REQUEST_FIELD_INVALID", Some("system_type")),
        "TC_3092" => error(
            &admin.case(case, &[("source_system_id", ABSENT_FIXTURE_ID)], &[])?,
            "INVALID_REQUEST",
            Some("version"),
        ),
        _ => Err(format!("unmapped source scenario {}", case.id).into()),
    }
}

fn update_source(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let mut previous = create_source(admin, SOURCE_CODE)?;
    let path = format!("{SOURCES}/{}", text(&previous, "id")?);
    if matches!(case.id.as_str(), "TC_1276" | "TC_3090") {
        previous =
            admin.send("PUT", &path, &json!({"version": previous["version"], "status": "disabled"}))?;
    }
    let response = admin.case(case, &[("source_system_id", text(&previous, "id")?)], &[])?;
    let saved = by_code(admin, SOURCE_CODE)?;
    match case.id.as_str() {
        "TC_1275" | "TC_3090" => {
            let data = &response["data"];
            let (name, status) = if case.id == "TC_1275" {
                (json!("集成测试来源更名"), "disabled")
            } else {
                (previous["name"].clone(), "active")
            };
            expect_field(data, "name", &name)?;
            expect_field(data, "status", &json!(status))?;
            expect_field(data, "code", &previous["code"])?;
            changed(&previous, data)?;
            if saved != *data {
                return Err("independent source read did not match the update response".into());
            }
        },
        "TC_1276" | "TC_3091" => {
            let code = if case.id == "TC_1276" { "CONFLICT" } else { "BUSINESS_RULE_BLOCKED" };
            error(&response, code, None)?;
            if saved != previous {
                return Err("rejected source update changed the original record".into());
            }
        },
        _ => unreachable!(),
    }
    Ok(())
}

fn mapping_payload(source: &str, external: &str, party: &str) -> Value {
    json!({
        "source_system_id": source, "object_type": "customer", "external_id": external,
        "internal_object_type": "party", "internal_object_id": party, "relation_role": "PRIMARY",
        "valid_from": 1_700_000_000u64
    })
}

fn verify_mapping(case: &Case, admin: &Admin<'_>) -> Result<()> {
    match case.id.as_str() {
        "TC_1279" => return error(&admin.case(case, &[], &[])?, "QUERY_INVALID", None),
        "TC_3093" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            return message_contains(&response, "排序");
        },
        _ => {},
    }
    let fixture = create_source(admin, SOURCE_CODE)?;
    let source = text(&fixture, "id")?;
    let party_fixture = super::parties::create_party(admin, "IT-MAP-PARTY")?;
    let party = text(&party_fixture, "id")?;
    let external = if case.id == "TC_3095" { format!("IT-CASE-{RUN}") } else { SOURCE_CODE.to_owned() };
    let previous = if matches!(case.id.as_str(), "TC_1278" | "TC_1281" | "TC_3094" | "TC_3095" | "TC_3096") {
        Some(admin.send("POST", MAPS, &mapping_payload(source, &external, party))?)
    } else {
        None
    };
    let second = if case.id == "TC_3096" { create_source(admin, "IT-second-source")? } else { Value::Null };
    if case.id == "TC_1278" {
        let other = create_source(admin, "IT-other-map-source")?;
        admin.send("POST", MAPS, &mapping_payload(text(&other, "id")?, &external, party))?;
    }
    let second_id = second["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID);
    let vars = [
        ("run_id", RUN),
        ("source_system_id", source),
        ("second_source_system_id", second_id),
        ("missing_source_system_id", ABSENT_FIXTURE_ID),
        ("customer_party_id", party),
    ];
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    let by_source = || admin.get(&format!("{MAPS}?source_system_id={source}"));
    match case.id.as_str() {
        "TC_1278" => {
            let item = one(data, 10)?;
            expect_field(item, "source_system_id", &json!(source))?;
            expect_field(item, "mapping_status", &json!("pending"))?;
            expect_field(item, "id", &previous.ok_or("missing seeded mapping")?["id"])
        },
        "TC_1280" => {
            text(data, "id")?;
            expect_field(data, "source_system_id", &json!(source))?;
            expect_field(data, "object_type", &json!("customer"))?;
            expect_field(data, "external_id", &json!(external))?;
            expect_field(data, "mapping_status", &json!("pending"))?;
            expect_field(data, "mapped_at", &Value::Null)?;
            expect_field(data, "mapped_by", &Value::Null)?;
            expect_field(one(&by_source()?, 20)?, "id", &data["id"])
        },
        "TC_1281" | "TC_3094" => {
            error(&response, "CONFLICT", None)?;
            expect_field(one(&by_source()?, 20)?, "id", &previous.ok_or("missing seeded mapping")?["id"])
        },
        "TC_1282" => {
            error(&response, "NOT_FOUND", None)?;
            empty(&admin.get(MAPS)?)
        },
        "TC_1283" | "TC_3097" | "TC_3098" => {
            let (code, field) = match case.id.as_str() {
                "TC_1283" => ("INVALID_REQUEST", Some("valid_from")),
                "TC_3097" => ("BUSINESS_RULE_BLOCKED", None),
                _ => ("INVALID_REQUEST", Some("internal_object_id")),
            };
            error(&response, code, field)?;
            empty(&by_source()?)
        },
        "TC_3095" | "TC_3096" => {
            let original = previous.ok_or("missing seeded mapping")?;
            if text(data, "id")? == text(&original, "id")? {
                return Err("independent map reused the original map ID".into());
            }
            if case.id == "TC_3095" {
                expect_field(data, "external_id", &json!(format!("it-case-{RUN}")))?;
                expect_field(&by_source()?, "total", &json!(2))
            } else {
                expect_field(data, "external_id", &json!(external))?;
                expect_field(data, "source_system_id", &json!(second_id))?;
                expect_field(one(&by_source()?, 20)?, "id", &original["id"])?;
                let second_list = admin.get(&format!("{MAPS}?source_system_id={second_id}"))?;
                expect_field(one(&second_list, 20)?, "id", &data["id"])
            }
        },
        _ => Err(format!("unmapped external mapping scenario {}", case.id).into()),
    }
}

fn verify_permissions(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let permission = match case.id.as_str() {
        "TC_3099" => "source_system:create",
        "TC_3103" => "external_identity_map:list",
        _ => "source_system:list",
    };
    let limited = admin.with_permissions(&[permission])?;
    let fixture = if matches!(case.id.as_str(), "TC_3101" | "TC_3103") {
        create_source(admin, SOURCE_CODE)?
    } else {
        Value::Null
    };
    let party = if case.id == "TC_3103" {
        super::parties::create_party(admin, "IT-LIMITED-PARTY")?
    } else {
        Value::Null
    };
    let vars = [
        ("run_id", RUN),
        ("source_system_id", fixture["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
        ("customer_party_id", party["id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
    ];
    let response = limited.case(case, &vars, &[])?;
    error(&response, "PERMISSION_DENIED", None)?;
    match case.id.as_str() {
        "TC_3100" => empty(&admin.get(&format!("{SOURCES}?code={SOURCE_CODE}"))?),
        "TC_3101" => {
            let saved = by_code(admin, SOURCE_CODE)?;
            expect_field(&saved, "name", &fixture["name"])?;
            expect_field(&saved, "version", &json!(number(&fixture, "version")?))
        },
        "TC_3103" => empty(&admin.get(MAPS)?),
        _ => Ok(()),
    }
}
