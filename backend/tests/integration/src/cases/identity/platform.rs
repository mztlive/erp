use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

pub(super) fn audit(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_161" => {
            let (id, _) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
            // Include an update by the same actor, so the filter must distinguish actions.
            ok(&session.request(
                "PUT",
                &format!("/admin/admins/{id}"),
                Some(&admin),
                Some(&json!({"name":"已更新的审计夹具"})),
                200,
            )?)?;
            let body = exercise(case, session, Some(&admin), &[("audit_actor_account", "admin")])?;
            ok(&body)?;
            expect_field(&body["data"], "total", &json!(1))?;
            let [row] = array(&body["data"], "items")? else {
                return Err("expected one filtered creation audit".into());
            };
            expect_field(row, "actor_account", &json!("admin"))?;
            expect_field(row, "action", &json!("admin.create"))?;
            expect_field(row, "resource_id", &json!(id))?;
            expect_field(row, "success", &json!(true))
        },
        "TC_162" => {
            let body =
                exercise(case, session, Some(&admin), &[("missing_resource_number", "ERP-IT-AUDIT-ABSENT")])?;
            ok(&body)?;
            expect_field(&body["data"], "items", &json!([]))?;
            expect_field(&body["data"], "total", &json!(0))
        },
        "TC_165" => {
            provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &["admin:list"], &[])?;
            let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
            let body = exercise(case, session, Some(&token), &[])?;
            failed(&body, "PERMISSION_DENIED")?;
            expect_field(&body, "requiredPermission", &json!("audit_log:list"))
        },
        "TC_1781" => {
            let role = create_role(session, &admin, ROLE_NAME, &[], &[])?;
            let ids = ["erp-it-audit-1", "erp-it-audit-2", "erp-it-audit-3"]
                .into_iter()
                .map(|account| create_account(session, &admin, account, TEST_PASSWORD, &role))
                .collect::<Result<Vec<_>>>()?;
            let first =
                get_data(session, &admin, "/admin/audit-logs?resource_type=admin&page=1&page_size=2")?;
            expect_field(&first, "total", &json!(3))?;
            let first_rows = array(&first, "items")?;
            ensure(first_rows.len() == 2, "expected two audits on first page")?;
            let body = exercise(case, session, Some(&admin), &[])?;
            ok(&body)?;
            expect_field(&body["data"], "total", &json!(3))?;
            let [second] = array(&body["data"], "items")? else {
                return Err("expected one audit on page two".into());
            };
            ensure(
                first_rows.iter().all(|entry| entry["id"] != second["id"]),
                "duplicate audit across pages",
            )?;
            for audit in first_rows.iter().chain(std::iter::once(second)) {
                let resource_id = text(audit, "resource_id")?;
                ensure(ids.iter().any(|id| id == resource_id), "audit page contains an unexpected target")?;
                expect_field(audit, "resource_type", &json!("admin"))?;
            }
            Ok(())
        },
        "TC_1786" => {
            let (id, _) = provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
            ok(&session.request(
                "PUT",
                &format!("/admin/admins/{id}"),
                Some(&admin),
                Some(&json!({"name":"已更新的审计夹具"})),
                200,
            )?)?;
            let body = exercise(case, session, Some(&admin), &[("audit_actor_account", "admin")])?;
            ok(&body)?;
            let expected =
                get_data(session, &admin, "/admin/audit-logs?actor_account=admin&action=admin.update")?;
            expect_field(&body, "data", &expected)?;
            expect_field(&expected, "total", &json!(1))?;
            let [row] = array(&expected, "items")? else {
                return Err("expected one audit for the fixture edit".into());
            };
            expect_field(row, "actor_account", &json!("admin"))?;
            expect_field(row, "action", &json!("admin.update"))?;
            expect_field(row, "resource_id", &json!(id))
        },
        _ => Err(format!("unknown audit scenario {}", case.id).into()),
    }
}

pub(super) fn empty_notifications(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
    let token = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    let body = exercise(case, session, Some(&token), &[])?;
    ok(&body)?;
    if case.id == "TC_684" {
        expect_field(&body["data"], "updated_count", &json!(0))?;
    } else {
        expect_field(&body["data"], "items", &json!([]))?;
        expect_field(&body["data"], "has_more", &json!(false))?;
        expect_field(&body["data"], "unread_count", &json!(0))?;
    }
    Ok(())
}

pub(super) fn invalid_path(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    let path = bind_template(&case.url, &[("background_job_id", ABSENT_FIXTURE_ID)])?;
    let authorization = format!("Bearer {admin}");
    let response = session.send(&case.method, &path, &[("Authorization", &authorization)], None)?;
    ensure(response.status == case.expected_status, "unexpected HTTP status for invalid path enum")?;
    let content_type = response.headers.get("content-type").and_then(|value| value.to_str().ok());
    ensure(
        content_type.is_some_and(|value| value.starts_with("text/plain")),
        "expected a plain text path rejection",
    )?;
    ensure(!response.body.is_empty(), "expected a path-parameter error body")
}

pub(super) fn approval_definition(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    match case.id.as_str() {
        "TC_138" => {
            let body = exercise(case, session, Some(&admin), &[])?;
            ok(&body)?;
            let definition = find(array(&body, "data")?, "document_type", "stock_adjustment")?;
            text(definition, "configuration_status")?;
            Ok(())
        },
        "TC_139" => {
            provision(session, &admin, TEST_ACCOUNT, TEST_PASSWORD, &[], &[])?;
            let viewer = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
            let body = exercise(case, session, Some(&viewer), &[])?;
            failed(&body, "PERMISSION_DENIED")?;
            expect_field(&body, "data", &Value::Null)
        },
        "TC_145" | "TC_147" | "TC_148" | "TC_1760" | "TC_1761" | "TC_1762" => {
            draft_from_catalog(case, session, &admin)
        },
        "TC_150" | "TC_157" | "TC_158" | "TC_1768" => {
            let original = seed_draft(session, &admin, "erp-it-original-draft")?;
            let id = text(&original, "definition_id")?;
            let version = original["definition_lock_version"]
                .as_u64()
                .ok_or("missing definition lock version")?
                .to_string();
            let path = format!("/admin/approval-process-definitions/{id}");
            let body = exercise(
                case,
                session,
                Some(&admin),
                &[
                    ("definition_id", id),
                    ("definition_lock_version", &version),
                    ("request_key", "erp-it-check-draft"),
                ],
            )?;
            if case.id == "TC_150" {
                ok(&body)?;
                expect_field(&body, "data", &original)?;
                text(&body["data"], "definition_id")?;
                text(&body["data"], "status")?;
                array(&body["data"], "nodes")?;
                array(&body["data"], "copy_rules")?;
            } else {
                let code =
                    if case.id == "TC_157" { "APPROVAL_DEFINITION_INVALID" } else { "INVALID_REQUEST" };
                failed(&body, code)?;
                ensure(
                    get_data(session, &admin, &path)? == original,
                    "rejected action changed draft definition",
                )?;
            }
            Ok(())
        },
        _ => Err(format!("unknown approval definition scenario {}", case.id).into()),
    }
}

fn seed_draft(session: &TestSession, admin: &str, key: &str) -> Result<Value> {
    let response = session.request("POST", "/admin/approval-process-definitions/drafts", Some(admin),
        Some(&json!({
            "document_type": "stock_adjustment", "name": "库存审批集成测试", "draft_source": "EMPTY", "idempotency_key": key,
        })), 200)?;
    ok(&response)?;
    expect_field(&response["data"], "status", &json!("DRAFT"))?;
    Ok(response["data"].clone())
}

fn draft_from_catalog(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let key = "erp-it-draft-request";
    let original = match case.id.as_str() {
        "TC_148" => Some(seed_draft(session, admin, "erp-it-draft-first")?),
        "TC_1760" | "TC_1761" => Some(seed_draft(session, admin, key)?),
        _ => None,
    };
    let versions_path = "/admin/approval-processes/stock_adjustment/versions";
    let before = get_array(session, admin, versions_path)?;
    if case.id == "TC_147" {
        ensure(
            before.iter().all(|version| version["status"] != "PUBLISHED"),
            "fixture unexpectedly has a published approval definition",
        )?;
    }
    let body = exercise(case, session, Some(admin), &[("request_key", key)])?;
    match case.id.as_str() {
        "TC_145" | "TC_1760" => {
            ok(&body)?;
            expect_field(&body["data"], "status", &json!("DRAFT"))?;
            expect_field(&body["data"], "nodes", &json!([]))?;
            let id = text(&body["data"], "definition_id")?;
            if let Some(original) = original {
                expect_field(&body, "data", &original)?;
                ensure(
                    get_array(session, admin, versions_path)? == before,
                    "draft replay created another version",
                )?;
                let logs = audit_items(
                    session,
                    admin,
                    "resource_type=approval_process_definition&action=approval_definition.create_draft&success=true",
                )?;
                ensure(
                    logs.iter().filter(|log| log["resource_id"] == id).count() == 1,
                    "draft replay did not leave exactly one success audit",
                )?;
            }
            Ok(())
        },
        "TC_147" | "TC_148" | "TC_1761" | "TC_1762" => {
            let code = match case.id.as_str() {
                "TC_147" => "APPROVAL_DRAFT_SOURCE_NOT_AVAILABLE",
                "TC_148" => "CONFLICT",
                "TC_1761" => "APPROVAL_IDEMPOTENCY_PAYLOAD_CONFLICT",
                _ => "APPROVAL_DEFINITION_INVALID",
            };
            failed(&body, code)?;
            if case.id == "TC_147" {
                text(&body["data"], "correlation_id")?;
            }
            ensure(
                get_array(session, admin, versions_path)? == before,
                "rejected creation command changed approval versions",
            )
        },
        _ => unreachable!(),
    }
}

pub(super) fn validation(case: &Case, session: &TestSession) -> Result<()> {
    let admin = session.login_admin()?;
    validation_for_actor(case, session, &admin)
}

pub(super) fn validation_for_actor(case: &Case, session: &TestSession, admin: &str) -> Result<()> {
    let mut vars = vec![
        ("run_id", "identity-validation"),
        ("managed_account_id", ABSENT_FIXTURE_ID),
        ("procurement_account_id", ABSENT_FIXTURE_ID),
        ("missing_account_id", ABSENT_FIXTURE_ID),
        ("missing_export_role_id", ABSENT_FIXTURE_ID),
        ("missing_copy_receipt_id", ABSENT_FIXTURE_ID),
        ("copy_receipt_id", ABSENT_FIXTURE_ID),
        ("missing_instance_id", ABSENT_FIXTURE_ID),
        ("instance_id", ABSENT_FIXTURE_ID),
        ("approval_work_item_id", ABSENT_FIXTURE_ID),
        ("task_version", "1"),
        ("request_key", "erp-it-validation"),
        ("instance_version", "1"),
        ("execution_version", "1"),
        ("adjustment_id", ABSENT_FIXTURE_ID),
        ("document_version", "1"),
        ("approval_binding_version", "1"),
        ("missing_definition_id", ABSENT_FIXTURE_ID),
        ("eligible_approver_id", ABSENT_FIXTURE_ID),
        ("missing_notification_id", ABSENT_FIXTURE_ID),
        ("last_notification_id", ABSENT_FIXTURE_ID),
        ("transfer_request_id", "erp-it-invalid-transfer"),
        ("missing_background_job_id", ABSENT_FIXTURE_ID),
        ("background_job_id", ABSENT_FIXTURE_ID),
        ("missing_work_item_id", ABSENT_FIXTURE_ID),
        ("work_item_id", ABSENT_FIXTURE_ID),
    ];
    let definition;
    let version;
    if case.id == "TC_153" {
        definition = seed_draft(session, admin, "erp-it-validation-seed")?;
        version = definition["definition_lock_version"]
            .as_u64()
            .ok_or("missing definition lock version")?
            .to_string();
        vars.push(("definition_id", text(&definition, "definition_id")?));
        vars.push(("definition_lock_version", &version));
    }
    let original = if matches!(case.id.as_str(), "TC_1711" | "TC_1712") {
        Some(get_data(session, admin, "/account/approval-copies")?)
    } else {
        None
    };
    let body = exercise(case, session, Some(admin), &vars)?;
    let code = match case.id.as_str() {
        "TC_022" | "TC_026" | "TC_028" | "TC_030" | "TC_034" | "TC_048" | "TC_060" | "TC_061" | "TC_084"
        | "TC_103" | "TC_116" | "TC_164" | "TC_1530" | "TC_1535" | "TC_1540" | "TC_1679" | "TC_1785"
        | "TC_2456" | "TC_2609" | "TC_2622" => "QUERY_INVALID",
        "TC_036" | "TC_055" | "TC_130" | "TC_149" | "TC_153" | "TC_758" | "TC_1545" | "TC_2619" => {
            "REQUEST_FIELD_INVALID"
        },
        "TC_083" | "TC_099" | "TC_105" | "TC_110" | "TC_151" | "TC_682" | "TC_770" | "TC_777" | "TC_1538"
        | "TC_1570" | "TC_1605" => "NOT_FOUND",
        "TC_095" | "TC_096" | "TC_097" | "TC_101" | "TC_134" | "TC_137" | "TC_144" | "TC_1722"
        | "TC_1723" | "TC_1725" => "BUSINESS_RULE_BLOCKED",
        "TC_1529" => "DATA_SCOPE_CHANGED",
        _ => "INVALID_REQUEST",
    };
    failed(&body, code)?;
    if matches!(
        case.id.as_str(),
        "TC_083"
            | "TC_099"
            | "TC_105"
            | "TC_110"
            | "TC_151"
            | "TC_777"
            | "TC_1538"
            | "TC_1679"
            | "TC_1706"
            | "TC_1707"
            | "TC_1711"
            | "TC_1712"
            | "TC_2454"
            | "TC_2455"
            | "TC_2608"
            | "TC_2609"
            | "TC_2621"
    ) {
        expect_field(&body, "data", &Value::Null)?;
    }
    if matches!(case.id.as_str(), "TC_095" | "TC_1723") {
        expect_field(&body, "retryable", &json!(false))?;
    }
    let field = match case.id.as_str() {
        "TC_130" => Some("decision"),
        "TC_149" => Some("draft_source"),
        "TC_153" => Some("nodes[0].display_order"),
        "TC_163" | "TC_1533" => Some("page_size"),
        "TC_758" => Some("kind"),
        "TC_1545" => Some("target_user_id"),
        "TC_2619" => Some("version"),
        _ => None,
    };
    if let Some(field) = field {
        ensure(!body["fieldErrors"][field].is_null(), &format!("expected fieldErrors to include {field}"))?;
    }
    if let Some(original) = original {
        ensure(
            get_data(session, admin, "/account/approval-copies")? == original,
            "invalid read command changed approval copies",
        )?;
    }
    if matches!(case.id.as_str(), "TC_757" | "TC_758") {
        let transfers = get_data(session, admin, "/account/data-transfers")?;
        ensure(array(&transfers, "items")?.is_empty(), "invalid transfer unexpectedly created a task")?;
    }
    Ok(())
}
