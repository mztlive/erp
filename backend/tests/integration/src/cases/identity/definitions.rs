use super::*;

const DEFINITIONS: &str = "/admin/approval-process-definitions";
const VERSIONS: &str = "/admin/approval-processes/stock_adjustment/versions";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let approver = create_approver(session, &admin, TEST_ACCOUNT)?;
    let stock = "stock_adjustment";
    match case.id.as_str() {
        "TC_140" | "TC_146" | "TC_156" | "TC_160" | "TC_1771" => {
            let published = create_published(session, &admin, stock, &approver, "first")?;
            handle_published(case, session, &admin, &approver, published)
        },
        "TC_142" | "TC_143" => {
            let (other, _) = provision(
                session,
                &admin,
                "erp-it-ineligible-approval",
                TEST_PASSWORD,
                &["admin:list"],
                &[],
            )?;
            if case.id == "TC_143" {
                let suspended = session.request(
                    "PUT",
                    &format!("/admin/admins/{other}"),
                    Some(&admin),
                    Some(&json!({"status":"suspended"})),
                    200,
                )?;
                ok(&suspended)?;
            }
            let body = exercise(case, session, Some(&admin), &[("assignee_search", TEST_ACCOUNT)])?;
            ok(&body)?;
            let rows = array(&body, "data")?;
            ensure(
                rows.len() <= if case.id == "TC_142" { 20 } else { 50 },
                "candidate list exceeded requested limit",
            )?;
            if case.id == "TC_142" {
                expect_field(find(rows, "user_id", &approver)?, "name", &json!(ACCOUNT_NAME))?;
                ensure(
                    rows.iter().all(|row| row["user_id"] != other),
                    "ineligible approver appeared in search",
                )
            } else {
                find(rows, "user_id", &approver)?;
                ensure(
                    rows.iter().all(|row| row["user_id"] != other),
                    "copy candidates include a suspended account",
                )
            }
        },
        "TC_152" | "TC_154" | "TC_155" | "TC_1763" | "TC_1764" | "TC_1765" | "TC_1766" | "TC_1767"
        | "TC_1769" | "TC_1770" => change_definition(case, session, &admin, &approver),
        _ => Err(format!("unknown approval definition scenario {}", case.id).into()),
    }
}

pub(super) fn create_approver(session: &TestSession, admin: &str, account: &str) -> Result<String> {
    Ok(provision(
        session,
        admin,
        account,
        TEST_PASSWORD,
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "stock_adjustment:detail",
            "work_item:list",
            "work_item:detail",
        ],
        &[],
    )?
    .0)
}

pub(super) fn create_published(
    session: &TestSession,
    admin: &str,
    doc_type: &str,
    approver: &str,
    key: &str,
) -> Result<Value> {
    let draft = draft(session, admin, doc_type, key)?;
    let drafted = save_nodes(
        session,
        admin,
        &draft,
        &format!("{key}-nodes"),
        json!([node("仓储复核", 1, approver)]),
        None,
    )?;
    publish(session, admin, &drafted, &format!("{key}-publish"))
}

pub(super) fn draft(session: &TestSession, admin: &str, doc_type: &str, key: &str) -> Result<Value> {
    let response = session.request("POST", &format!("{DEFINITIONS}/drafts"), Some(admin), Some(&json!({
        "document_type":doc_type, "name":format!("集成审批 {key}"), "draft_source":"EMPTY", "idempotency_key":key,
    })), 200)?;
    ok(&response)?;
    expect_field(&response["data"], "status", &json!("DRAFT"))?;
    Ok(response["data"].clone())
}

pub(super) fn node(name: &str, order: u32, approver: &str) -> Value {
    json!({"node_name":name,"display_order":order,"assignee_user_id":approver})
}

pub(super) fn save_nodes(
    session: &TestSession,
    admin: &str,
    definition: &Value,
    key: &str,
    nodes: Value,
    copies: Option<Value>,
) -> Result<Value> {
    let id = text(definition, "definition_id")?;
    let path = format!("{DEFINITIONS}/{id}/nodes");
    let mut payload = json!({
        "expected_definition_lock_version": lock_version(definition)?, "idempotency_key":key,"nodes":nodes,
    });
    if let Some(copies) = copies {
        payload["copy_rules"] = copies;
    }
    let response = session.request("PUT", &path, Some(admin), Some(&payload), 200)?;
    ok(&response)?;
    Ok(response["data"].clone())
}

pub(super) fn publish(session: &TestSession, admin: &str, definition: &Value, key: &str) -> Result<Value> {
    let id = text(definition, "definition_id")?;
    let response = session.request(
        "POST",
        &format!("{DEFINITIONS}/{id}/publish"),
        Some(admin),
        Some(&json!({
            "expected_definition_lock_version":lock_version(definition)?,"idempotency_key":key,
        })),
        200,
    )?;
    ok(&response)?;
    expect_field(&response["data"], "status", &json!("PUBLISHED"))?;
    Ok(response["data"].clone())
}

fn lock_version(definition: &Value) -> Result<String> {
    definition["definition_lock_version"]
        .as_u64()
        .map(|n| n.to_string())
        .ok_or_else(|| "missing approval definition lock".into())
}

fn handle_published(
    case: &Case,
    session: &TestSession,
    admin: &str,
    approver: &str,
    original: Value,
) -> Result<()> {
    let original_id = text(&original, "definition_id")?;
    let stock = "stock_adjustment";
    let draft = match case.id.as_str() {
        "TC_140" | "TC_156" | "TC_1771" => Some(draft(session, admin, stock, "second")?),
        _ => None,
    };
    let prepared = if case.id == "TC_156" {
        let draft = draft.as_ref().ok_or("missing replacement draft")?;
        Some(save_nodes(
            session,
            admin,
            draft,
            "second-nodes",
            json!([node("更换后的仓库审批", 1, approver)]),
            None,
        )?)
    } else {
        None
    };
    let target = prepared.as_ref().or(draft.as_ref()).unwrap_or(&original);
    let id = text(target, "definition_id")?;
    let version = lock_version(target)?;
    let body = exercise(
        case,
        session,
        Some(admin),
        &[
            ("definition_id", id),
            ("definition_lock_version", &version),
            ("request_key", "erp-it-approval-user-request"),
        ],
    )?;
    match case.id.as_str() {
        "TC_140" => {
            ok(&body)?;
            let list = array(&body, "data")?;
            ensure(list.len() == 2, "expected two stock adjustment definitions")?;
            expect_field(find(list, "definition_id", original_id)?, "status", &json!("PUBLISHED"))?;
            expect_field(find(list, "definition_id", id)?, "status", &json!("DRAFT"))?;
            ensure(
                original["definition_version"] != target["definition_version"],
                "business definition versions were reused",
            )
        },
        "TC_146" => {
            ok(&body)?;
            let copied = &body["data"];
            expect_field(copied, "status", &json!("DRAFT"))?;
            ensure(text(copied, "definition_id")? != original_id, "copy reused published identity")?;
            let [copied_node] = array(copied, "nodes")? else {
                return Err("published node was not copied".into());
            };
            let [original_node] = array(&original, "nodes")? else {
                return Err("fixture published node was missing".into());
            };
            for field in ["node_name", "assignee_user_id", "display_order", "assignee_source"] {
                expect_field(copied_node, field, &original_node[field])?;
            }
            expect_field(copied, "copy_rules", &original["copy_rules"])
        },
        "TC_156" => {
            ok(&body)?;
            expect_field(&body["data"], "definition_id", &json!(id))?;
            expect_field(&body["data"], "status", &json!("PUBLISHED"))?;
            let retired = get_data(session, admin, &format!("{DEFINITIONS}/{original_id}"))?;
            expect_field(&retired, "status", &json!("RETIRED"))
        },
        "TC_160" | "TC_1771" => {
            let code = if case.id == "TC_160" {
                "APPROVAL_DEFINITION_VERSION_CONFLICT"
            } else {
                "BUSINESS_RULE_BLOCKED"
            };
            failed(&body, code)?;
            if case.id == "TC_160" {
                expect_field(&body, "retryable", &json!(true))?;
            }
            let retained = get_data(session, admin, &format!("{DEFINITIONS}/{original_id}"))?;
            ensure(retained == original, "rejected retirement modified currently published approval")
        },
        _ => unreachable!(),
    }
}

fn change_definition(case: &Case, session: &TestSession, admin: &str, approver: &str) -> Result<()> {
    let initial = draft(session, admin, "stock_adjustment", "fixture-definition")?;
    let draft_id = text(&initial, "definition_id")?;
    let initial_lock = lock_version(&initial)?;
    let key = "erp-it-approval-test-command";
    let one = json!([node("预置审批节点", 1, approver)]);
    let mut current = initial.clone();
    let mut unreferenced = String::new();

    if matches!(case.id.as_str(), "TC_154" | "TC_155" | "TC_1764" | "TC_1769" | "TC_1770") {
        current = save_nodes(session, admin, &initial, "fixture-first-save", one, None)?;
    }
    if case.id == "TC_155" {
        current = publish(session, admin, &current, "fixture-publish")?;
    }
    if case.id == "TC_1767" {
        let two = json!([node("引用节点", 1, approver), node("保留节点", 2, approver)]);
        current = save_nodes(session, admin, &initial, "fixture-two-nodes", two, None)?;
        let values = array(&current, "nodes")?;
        unreferenced = text(find(values, "node_name", "保留节点")?, "node_id")?.to_owned();
        let preserved_nodes = values.iter().map(|node| json!({
            "node_id":node["node_id"],"node_name":node["node_name"],"display_order":node["display_order"],"assignee_user_id":approver,
        })).collect::<Vec<_>>();
        current = save_nodes(
            session,
            admin,
            &current,
            "fixture-referenced-nodes",
            json!(preserved_nodes),
            Some(json!([{"trigger":"NODE_APPROVED","node_order":1,"recipient_user_ids":[approver]}])),
        )?;
    }

    let current_lock = lock_version(&current)?;
    let saved_lock = if case.id == "TC_1764" { &initial_lock } else { &current_lock };
    let vars = [
        ("definition_id", draft_id),
        ("definition_lock_version", saved_lock.as_str()),
        ("eligible_approver_id", approver),
        ("copy_recipient_user_id", approver),
        ("request_key", key),
        ("unreferenced_node_id", unreferenced.as_str()),
    ];
    let viewer = if case.id == "TC_1763" {
        provision(
            session,
            admin,
            "erp-it-definition-reader",
            TEST_PASSWORD,
            &["approval_process:read"],
            &[],
        )?;
        session.login("erp-it-definition-reader", TEST_PASSWORD)?
    } else {
        admin.to_owned()
    };
    if case.id == "TC_1769" {
        let response = session.request(
            "PUT",
            &format!("/admin/admins/{approver}"),
            Some(admin),
            Some(&json!({"status":"suspended"})),
            200,
        )?;
        ok(&response)?;
    }
    let prior = if case.id == "TC_1770" { Some(publish(session, admin, &current, key)?) } else { None };
    let body = exercise(case, session, Some(&viewer), &vars)?;
    let data = &body["data"];
    match case.id.as_str() {
        "TC_152" | "TC_1766" => {
            ok(&body)?;
            let [node] = array(data, "nodes")? else { return Err("expected one saved approval node".into()) };
            text(node, "node_id")?;
            text(node, "node_key")?;
            expect_field(node, "display_order", &json!(1))?;
            expect_field(node, "node_name", &json!("仓储复核"))?;
            expect_field(node, "assignee_user_id", &json!(approver))?;
            ensure(
                lock_version(data)?.parse::<u64>()? > current_lock.parse::<u64>()?,
                "definition lock did not advance",
            )?;
            if case.id == "TC_1766" {
                let [rule] = array(data, "copy_rules")? else {
                    return Err("copy rule was not persisted".into());
                };
                expect_field(rule, "trigger", &json!("APPROVED"))?;
                expect_field(rule, "recipient_user_ids", &json!([approver]))?;
                publish(session, admin, data, "fixture-publish-copy")?;
            }
            Ok(())
        },
        "TC_1770" => {
            ok(&body)?;
            expect_field(&body, "data", prior.as_ref().ok_or("missing original publication")?)?;
            ensure(
                get_array(session, admin, VERSIONS)?.len() == 1,
                "publishing again duplicated approval definition",
            )?;
            let audit = audit_items(
                session,
                admin,
                "action=approval_definition.publish&resource_type=approval_process_definition&success=true",
            )?;
            ensure(
                audit.iter().filter(|entry| entry["resource_id"] == draft_id).count() == 1,
                "duplicate publication audit",
            )
        },
        _ => {
            let code = match case.id.as_str() {
                "TC_154" | "TC_1764" => "APPROVAL_DEFINITION_VERSION_CONFLICT",
                "TC_155" => "APPROVAL_DEFINITION_NOT_DRAFT",
                "TC_1763" => "NOT_FOUND",
                "TC_1765" => "APPROVAL_DEFINITION_INVALID",
                _ => "INVALID_REQUEST",
            };
            failed(&body, code)?;
            if matches!(case.id.as_str(), "TC_154" | "TC_1764") {
                expect_field(&body, "retryable", &json!(true))?;
            }
            if case.id == "TC_1763" {
                expect_field(&body, "data", &Value::Null)?;
            }
            let unchanged = get_data(session, admin, &format!("{DEFINITIONS}/{draft_id}"))?;
            ensure(unchanged == current, "rejected operation changed approval definition")
        },
    }
}
