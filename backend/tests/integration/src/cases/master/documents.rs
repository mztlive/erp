use serde_json::{Value, json};

use super::{Admin, empty, error, message_contains, number, one, text};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, expect_field};

const DOCUMENTS: &str = "/admin/business-documents";
const ACTIONS: &str = "/admin/workflow-actions";
const RELATIONS: &str = "/admin/document-relations";
const PARTICIPANTS: &str = "/admin/document-participants";
const RUN: &str = "document-integration";
const DOC_NO: &str = "IT-SO-document-integration";
const DOC: &str = "00000000000040008000000000000011";
const OTHER: &str = "00000000000040008000000000000012";
const ANOTHER: &str = "00000000000040008000000000000013";
const NAME: &str = "测试销售";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    if case.expected_status == 403 {
        return verify_permissions(case, &admin);
    }
    match case.id.as_str() {
        "TC_468" | "TC_2164" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, "排序")
        },
        "TC_476" | "TC_485" | "TC_2159" => error(&admin.case(case, &[], &[])?, "QUERY_INVALID", None),
        "TC_2158" => error(&admin.case(case, &[], &[])?, "INVALID_REQUEST", Some("page_size")),
        "TC_2171" => {
            let response = admin.case(case, &[], &[])?;
            error(&response, "INVALID_REQUEST", None)?;
            message_contains(&response, "人员")
        },
        _ if case.url.starts_with(DOCUMENTS) => verify_documents(case, &admin),
        _ if case.url.starts_with(ACTIONS) => verify_actions(case, &admin),
        _ if case.url.starts_with(PARTICIPANTS) => verify_participants(case, &admin),
        _ => verify_relations(case, &admin),
    }
}

fn fixture_vars() -> [(&'static str, &'static str); 7] {
    [
        ("run_id", RUN),
        ("document_id", DOC),
        ("change_document_id", OTHER),
        ("another_document_id", ANOTHER),
        ("unrelated_document_id", DOC),
        ("missing_document_id", ABSENT_FIXTURE_ID),
        ("missing_external_identity_map_id", ABSENT_FIXTURE_ID),
    ]
}

pub(super) fn register(admin: &Admin<'_>, id: &str, kind: &str, no: &str) -> Result<Value> {
    admin.send("POST", DOCUMENTS, &json!({"id": id, "document_type": kind, "document_no": no}))
}

fn verify_document(data: &Value, id: &str, no: &str) -> Result<()> {
    expect_field(data, "id", &json!(id))?;
    expect_field(data, "document_type", &json!("sales_order"))?;
    expect_field(data, "document_no", &json!(no))?;
    number(data, "created_at")?;
    number(data, "version")?;
    Ok(())
}

fn verify_documents(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let mut vars = fixture_vars().to_vec();
    let before = if matches!(case.id.as_str(), "TC_467" | "TC_470" | "TC_473" | "TC_2157" | "TC_2163") {
        register(admin, DOC, "sales_order", DOC_NO)?
    } else {
        Value::Null
    };
    if case.id == "TC_467" {
        register(admin, OTHER, "sales_order", "IT-OTHER-SO")?;
        register(admin, ANOTHER, "purchase_order", DOC_NO)?;
    }
    let map = if case.id == "TC_2161" {
        let source = super::source::create_source(admin, "IT-DOCUMENT-SOURCE")?;
        admin.send("POST", "/admin/external-identity-maps", &json!({
            "source_system_id": source["id"], "object_type": "sales_order", "external_id": "IT-SO", "internal_object_type": "sales_order",
            "internal_object_id": DOC, "relation_role": "PRIMARY", "valid_from": 1_700_000_000u64,
        }))?
    } else {
        Value::Null
    };
    if case.id == "TC_2161" {
        vars.push(("external_identity_map_id", text(&map, "id")?));
    }
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_467" | "TC_2157" => {
            let item = one(data, if case.id == "TC_467" { 10 } else { 20 })?;
            verify_document(item, DOC, DOC_NO)
        },
        "TC_469" | "TC_473" | "TC_2160" | "TC_2161" => {
            let (id, document_no) = if case.id == "TC_2160" {
                (text(data, "id")?, format!("IT-AUTO-{RUN}"))
            } else {
                (DOC, DOC_NO.to_owned())
            };
            verify_document(data, id, &document_no)?;
            verify_document(&admin.get(&format!("{DOCUMENTS}/{id}"))?, id, &document_no)
        },
        "TC_470" | "TC_2163" => {
            if case.id == "TC_470" {
                if *data != before {
                    return Err("repeat document registration failed to return the original record".into());
                }
            } else {
                error(&response, "CONFLICT", None)?;
                error(
                    &admin.request("GET", &format!("{DOCUMENTS}/{ANOTHER}"), None, 404)?,
                    "NOT_FOUND",
                    None,
                )?;
            }
            let saved = admin.get(&format!("{DOCUMENTS}?document_type=sales_order&document_no={DOC_NO}"))?;
            verify_document(one(&saved, 20)?, DOC, DOC_NO)
        },
        "TC_471" | "TC_2162" => {
            error(
                &response,
                "INVALID_REQUEST",
                Some(if case.id == "TC_471" { "document_no" } else { "id" }),
            )?;
            empty(&admin.get(DOCUMENTS)?)
        },
        "TC_472" | "TC_474" => {
            error(&response, "NOT_FOUND", None)?;
            empty(&admin.get(DOCUMENTS)?)
        },
        _ => Err(format!("unmapped document scenario {}", case.id).into()),
    }
}

fn action(admin: &Admin<'_>, id: &str, kind: &str) -> Result<Value> {
    admin.send(
        "POST",
        ACTIONS,
        &json!({
            "document_id": id, "action_type": kind, "from_status": "DRAFT",
            "to_status": "SUBMITTED", "comment": "集成测试提交记录",
        }),
    )
}

fn verify_actions(case: &Case, admin: &Admin<'_>) -> Result<()> {
    if case.id != "TC_478" {
        register(admin, DOC, "sales_order", DOC_NO)?;
    }
    let seeded = if case.id == "TC_475" {
        register(admin, OTHER, "sales_order", "IT-OTHER-SO")?;
        action(admin, OTHER, "submit")?;
        action(admin, DOC, "void")?;
        action(admin, DOC, "submit")?
    } else {
        Value::Null
    };
    let response = admin.case(case, &fixture_vars(), &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_475" => {
            let item = one(data, 10)?;
            expect_field(item, "id", &seeded["id"])?;
            expect_field(item, "document_id", &json!(DOC))?;
            expect_field(item, "action_type", &json!("submit"))
        },
        "TC_477" => {
            text(data, "id")?;
            for (field, value) in [
                ("document_id", DOC),
                ("action_type", "submit"),
                ("from_status", "DRAFT"),
                ("to_status", "SUBMITTED"),
                ("comment", "集成测试提交记录"),
            ] {
                expect_field(data, field, &json!(value))?;
            }
            expect_field(data, "actor_id", &account_id(admin, "admin")?)?;
            let saved = admin.get(&format!("{ACTIONS}?document_id={DOC}"))?;
            expect_field(one(&saved, 20)?, "id", &data["id"])
        },
        "TC_478" | "TC_2165" | "TC_2166" | "TC_2167" | "TC_2168" => {
            let (code, field) = match case.id.as_str() {
                "TC_478" => ("NOT_FOUND", None),
                "TC_2165" => ("INVALID_REQUEST", Some("from_status")),
                _ => ("BUSINESS_RULE_BLOCKED", None),
            };
            error(&response, code, field)?;
            empty(&admin.get(ACTIONS)?)
        },
        _ => Err(format!("unmapped workflow action scenario {}", case.id).into()),
    }
}

fn relation(admin: &Admin<'_>, from: &str, to: &str) -> Result<Value> {
    admin.send(
        "POST",
        RELATIONS,
        &json!({"from_document_id": from, "to_document_id": to, "relation_type": "CHANGES"}),
    )
}

fn verify_relations(case: &Case, admin: &Admin<'_>) -> Result<()> {
    register(admin, DOC, "sales_order", DOC_NO)?;
    register(admin, OTHER, "sales_change_order", "IT-SC-OTHER")?;
    let initial = if case.id == "TC_479" {
        register(admin, ANOTHER, "sales_order", "IT-SO-ANOTHER")?;
        vec![relation(admin, OTHER, DOC)?, relation(admin, DOC, ANOTHER)?]
    } else if case.id == "TC_2169" {
        vec![relation(admin, OTHER, DOC)?]
    } else {
        Vec::new()
    };
    let response = admin.case(case, &fixture_vars(), &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_479" => {
            let items = data.as_array().ok_or("expected a list of document relations")?;
            if items.len() != initial.len() || initial.iter().any(|relation| !items.contains(relation)) {
                return Err(format!(
                    "document relation list did not contain both directional fixtures: {data}"
                )
                .into());
            }
            Ok(())
        },
        "TC_480" => expect_field(&response, "data", &json!([])),
        "TC_481" => {
            text(data, "id")?;
            expect_field(data, "from_document_id", &json!(OTHER))?;
            expect_field(data, "to_document_id", &json!(DOC))?;
            expect_field(data, "relation_type", &json!("CHANGES"))?;
            let saved = admin.get(&format!("/admin/documents/{DOC}/relations"))?;
            if saved != json!([data]) {
                return Err(format!("created document relation did not round-trip: {saved}").into());
            }
            Ok(())
        },
        "TC_482" | "TC_483" | "TC_2169" | "TC_2170" => {
            let (code, field) = match case.id.as_str() {
                "TC_482" => ("BUSINESS_RULE_BLOCKED", None),
                "TC_483" => ("NOT_FOUND", None),
                "TC_2169" => ("CONFLICT", None),
                _ => ("REQUEST_FIELD_INVALID", Some("relation_type")),
            };
            error(&response, code, field)?;
            let saved = admin.get(&format!("/admin/documents/{OTHER}/relations"))?;
            if saved != json!(initial) {
                return Err(format!("rejected mutation changed document relations: {saved}").into());
            }
            Ok(())
        },
        _ => Err(format!("unmapped document relation scenario {}", case.id).into()),
    }
}

fn account_id(admin: &Admin<'_>, account: &str) -> Result<Value> {
    let list = admin.get("/admin/admins")?;
    let entry = list
        .as_array()
        .and_then(|users| users.iter().find(|entry| entry["account"] == account))
        .ok_or_else(|| format!("missing fixture account {account}"))?;
    Ok(json!(text(entry, "id")?))
}

fn participant(admin: &Admin<'_>, user: &str) -> Result<Value> {
    admin.send("POST", PARTICIPANTS, &json!({
        "document_id": DOC, "participant_role": "owner_sales", "participant_user_id": user, "participant_name": NAME,
    }))
}

fn verify_participants(case: &Case, admin: &Admin<'_>) -> Result<()> {
    register(admin, DOC, "sales_order", DOC_NO)?;
    admin.with_permissions(&[])?;
    let user = account_id(admin, "api-integration-limited")?;
    let user_id = user.as_str().ok_or("missing participant user ID")?;
    let search = format!("{PARTICIPANTS}?user_id={user_id}");
    let mut vars = fixture_vars().to_vec();
    vars.push(("sales_account_id", user_id));
    let before = if case.id == "TC_484" {
        participant(admin, account_id(admin, "admin")?.as_str().ok_or("missing admin ID")?)?;
        Some(participant(admin, user_id)?)
    } else {
        None
    };
    let response = admin.case(case, &vars, &[])?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_484" => {
            let original = before.ok_or("missing participant fixture")?;
            expect_field(&response, "data", &json!([original]))?;
            expect_field(&original, "participant_role", &json!("owner_sales"))?;
            expect_field(&original, "participant_name", &json!(NAME))
        },
        "TC_486" | "TC_2172" => {
            expect_field(data, "document_id", &json!(DOC))?;
            expect_field(data, "participant_user_id", &user)?;
            expect_field(data, "participant_name", &json!(NAME))?;
            expect_field(
                data,
                "participant_role",
                &json!(if case.id == "TC_486" { "owner_sales" } else { "co_sales" }),
            )?;
            expect_field(data, "recorded_by", &account_id(admin, "admin")?)?;
            if admin.get(&search)? != json!([data]) {
                return Err("participant could not be read back".into());
            }
            Ok(())
        },
        "TC_487" | "TC_2173" => {
            if case.id == "TC_487" {
                error(&response, "INVALID_REQUEST", Some("participant_name"))?;
            } else {
                error(&response, "NOT_FOUND", None)?;
            }
            if admin.get(&search)? != json!([]) {
                return Err("invalid document participant request added a participant".into());
            }
            Ok(())
        },
        _ => Err(format!("unmapped document participant scenario {}", case.id).into()),
    }
}

fn verify_permissions(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let alternate = if case.id == "TC_2174" { "workflow_action:list" } else { "business_document:list" };
    let limited = admin.with_permissions(&[alternate])?;
    let user = account_id(admin, "admin")?;
    let mut vars = fixture_vars().to_vec();
    vars.push(("sales_account_id", user.as_str().ok_or("missing admin ID")?));
    if case.id != "TC_2176" {
        register(admin, DOC, "sales_order", DOC_NO)?;
    }
    if case.id == "TC_2180" {
        register(admin, OTHER, "sales_change_order", "IT-CHANGE-OTHER")?;
    }
    let response = limited.case(case, &vars, &[])?;
    error(&response, "PERMISSION_DENIED", None)?;
    expect_field(&response, "data", &Value::Null)?;
    match case.id.as_str() {
        "TC_2176" => empty(&admin.get(DOCUMENTS)?),
        "TC_2178" => empty(&admin.get(ACTIONS)?),
        "TC_2180" | "TC_2182" => {
            let path = if case.id == "TC_2180" {
                format!("/admin/documents/{DOC}/relations")
            } else {
                format!("{PARTICIPANTS}?user_id={}", user.as_str().ok_or("missing admin ID")?)
            };
            if admin.get(&path)? != json!([]) {
                return Err("forbidden document write created a record".into());
            }
            Ok(())
        },
        _ => Ok(()),
    }
}
