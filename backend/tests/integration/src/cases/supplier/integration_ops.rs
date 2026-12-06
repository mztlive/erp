use super::*;
use crate::spec::ABSENT_FIXTURE_ID;

const INBOX: &str = "/admin/integration/inbox-messages";
const TASKS: &str = "/admin/integration/error-tasks";
const DIFF: &str = "/admin/integration/differences";
const RUN: &str = "fixture-1";
const DIFF_OBJECT: &str = "erp-it-reconciliation-object";

fn call(session: &TestSession, token: &str, method: &str, path: &str, data: Option<&Value>) -> Result<Value> {
    let response = session.request(method, path, Some(token), data, 200)?;
    expect_field(&response, "success", &json!(true))?;
    Ok(response["data"].clone())
}

fn source(session: &TestSession, admin: &str, code: &str) -> Result<String> {
    let source = call(
        session,
        admin,
        "POST",
        "/admin/source-systems",
        Some(&json!({"code":code,"name":format!("集成测试来源 {code}"),"system_type":"ERP"})),
    )?;
    Ok(string(&source, "id")?.to_owned())
}

fn incoming(
    session: &TestSession,
    admin: &str,
    source_id: &str,
    event: &str,
    fact: &str,
    received_at: Option<i64>,
) -> Result<Value> {
    call(
        session,
        admin,
        "POST",
        INBOX,
        Some(&json!({"source_system_id":source_id,"source_event_id":event,
        "message_type":"PAYMENT_SUCCEEDED","business_fact_key":fact,"payload_schema_version":"v1",
        "payload_reference":format!("it:payment:{RUN}"),"received_at":received_at})),
    )
}

fn initial_message(session: &TestSession, admin: &str, source_id: &str) -> Result<Value> {
    incoming(
        session,
        admin,
        source_id,
        &format!("IT-EVENT-{RUN}"),
        &format!("IT-PAYMENT-{RUN}"),
        Some(1_700_000_050),
    )
}

fn read_message(session: &TestSession, admin: &str, id: &str) -> Result<Value> {
    call(session, admin, "GET", &format!("{INBOX}/{id}"), None)
}

fn task(session: &TestSession, admin: &str, id: &str, owner: &str) -> Result<Value> {
    call(
        session,
        admin,
        "POST",
        TASKS,
        Some(&json!({"message_id":id,"error_class":"transient_failure","owner_user_id":owner})),
    )
}

fn require_work_item(session: &TestSession, admin: &str, task_id: &str) -> Result<Value> {
    let detail = call(session, admin, "GET", &format!("{TASKS}/{task_id}"), None)?;
    let id = string(&detail, "work_item_id")?;
    let work = call(session, admin, "GET", &format!("/admin/work-items/{id}"), None)?;
    expect_field(&work, "id", &json!(id))?;
    Ok(detail)
}

pub(super) fn two_tasks(session: &TestSession) -> Result<[Value; 2]> {
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let source = source(session, admin, "IT-WORK-ITEM-INTEGRATION-SOURCE")?;
    let create = |event, fact| {
        let message = incoming(session, admin, &source, event, fact, None)?;
        let task = task(session, admin, string(&message, "id")?, &fixture.maintainer_id)?;
        require_work_item(session, admin, string(&task, "id")?)
    };
    Ok([
        create("IT-WORK-ITEM-EVENT-FIRST", "IT-WORK-ITEM-FACT-FIRST")?,
        create("IT-WORK-ITEM-EVENT-SECOND", "IT-WORK-ITEM-FACT-SECOND")?,
    ])
}

fn expect_total(session: &TestSession, admin: &str, path: &str, total: u64) -> Result<()> {
    expect_field(&call(session, admin, "GET", path, None)?, "total", &json!(total))
}

fn inbound(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_595" {
        let admin = session.login_admin()?;
        return error(&response(case, session, Some(&admin), &[])?, "QUERY_INVALID", None);
    }
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let first = source(session, admin, "IT-INBOX-SOURCE")?;
    let initial = initial_message(session, admin, &first)?;
    let message_id = string(&initial, "id")?;
    if case.id == "TC_2310" {
        task(session, admin, message_id, &fixture.maintainer_id)?;
    }
    let response = response(case, session, Some(admin), &[("inbox_message_id", message_id)])?;
    if case.id == "TC_2310" {
        error(&response, "CONFLICT", None)?;
        check(
            read_message(session, admin, message_id)? == initial,
            "rejected writeback modified the message",
        )?;
        return expect_total(session, admin, TASKS, 1);
    }
    expect_field(&response["data"], "status", &json!("failed"))?;
    let tasks = call(session, admin, "GET", &format!("{TASKS}?message_id={message_id}"), None)?;
    let [task] = array(&tasks, "items")? else {
        return Err("failed writeback should generate one error task".into());
    };
    expect_field(task, "error_class", &json!("transient_failure"))?;
    require_work_item(session, admin, string(task, "id")?)?;
    Ok(())
}

pub(super) fn errors(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let source = source(session, admin, "IT-ERROR-TASK-SOURCE")?;
    let message = initial_message(session, admin, &source)?;
    let message_id = string(&message, "id")?;
    let task_record = if matches!(case.id.as_str(), "TC_605" | "TC_607" | "TC_2311" | "TC_2316") {
        Some(task(session, admin, message_id, &fixture.maintainer_id)?)
    } else {
        None
    };
    let task_id = match &task_record {
        Some(task) => string(task, "id")?,
        None => ABSENT_FIXTURE_ID,
    };
    let missing_owner = if case.id == "TC_2315" {
        Some(operator(session, admin, "integration-owner-no-org", &[])?.0)
    } else {
        None
    };
    let first = if case.id == "TC_2311" {
        let other = incoming(session, admin, &source, "IT-OTHER-EVENT", "IT-OTHER-FACT", None)?;
        task(session, admin, string(&other, "id")?, &fixture.maintainer_id)?;
        Some(call(session, admin, "GET", &format!("{TASKS}?page=1&page_size=1"), None)?)
    } else {
        None
    };
    let scope = match &first {
        Some(first) => string(first, "scope_version")?,
        None => "",
    };
    let response = response(
        case,
        session,
        Some(admin),
        &[
            ("inbox_message_id", message_id),
            ("error_task_id", task_id),
            ("integration_owner_id", &fixture.maintainer_id),
            ("missing_error_task_id", ABSENT_FIXTURE_ID),
            ("missing_inbox_message_id", ABSENT_FIXTURE_ID),
            ("owner_without_org_id", missing_owner.as_deref().unwrap_or_default()),
            ("integration_scope_version", scope),
            ("business_object_id", DIFF_OBJECT),
        ],
    )?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_605" => {
            let [row] = array(data, "items")? else { return Err("expected one matching error task".into()) };
            expect_field(row, "id", &json!(task_id))?;
            expect_field(row, "message_id", &json!(message_id))?;
            expect_field(row, "error_class", &json!("transient_failure"))?;
            expect_field(data, "total", &json!(1))?;
            string(data, "scope_version")?;
            Ok(())
        },
        "TC_607" => {
            expect_field(data, "id", &json!(task_id))?;
            expect_field(data, "message_id", &json!(message_id))?;
            let audit = array(data, "audit_history")?;
            check(
                audit.iter().any(|event| event["action"] == "创建集成异常任务"),
                "registration audit is not visible",
            )?;
            require_work_item(session, admin, task_id)?;
            Ok(())
        },
        "TC_610" => {
            error(&response, "NOT_FOUND", None)?;
            expect_total(session, admin, TASKS, 0)
        },
        "TC_609" | "TC_2313" => {
            expect_field(data, "error_class", &json!("transient_failure"))?;
            expect_field(data, "status", &json!("pending"))?;
            expect_field(data, "owner_user_id", &json!(fixture.maintainer_id))?;
            if case.id == "TC_609" {
                expect_field(data, "message_id", &json!(message_id))?;
            } else {
                expect_field(data, "message_id", &Value::Null)?;
                expect_field(data, "business_object_id", &json!(DIFF_OBJECT))?;
            }
            require_work_item(session, admin, string(data, "id")?)?;
            Ok(())
        },
        "TC_2311" => {
            expect_field(data, "scope_version", &json!(scope))?;
            expect_field(data, "total", &json!(2))?;
            expect_field(data, "page", &json!(2))?;
            let [second] = array(data, "items")? else {
                return Err("expected one error task on second page".into());
            };
            check(second["id"] != first.unwrap()["items"][0]["id"], "a task appeared on both pages")
        },
        "TC_2314" | "TC_2315" | "TC_2316" => {
            let (code, total) = match case.id.as_str() {
                "TC_2314" => ("BUSINESS_RULE_BLOCKED", 0),
                "TC_2315" => ("INVALID_REQUEST", 0),
                _ => ("CONFLICT", 1),
            };
            error(&response, code, None)?;
            expect_total(session, admin, TASKS, total)
        },
        _ => unreachable!(),
    }
}

pub(super) fn operator(
    session: &TestSession,
    admin: &str,
    account: &str,
    permissions: &[&str],
) -> Result<(String, String)> {
    let role = call(
        session,
        admin,
        "POST",
        "/admin/roles",
        Some(&json!({"name":account,"permissions":permissions})),
    )?;
    let role_id = role.as_str().ok_or("role fixture did not return ID")?;
    call(
        session,
        admin,
        "POST",
        "/admin/admins",
        Some(
            &json!({"account":account,"name":account,"password":session.admin_password(),"role_ids":[role_id]}),
        ),
    )?;
    Ok((account_id(session, admin, account)?, session.login(account, session.admin_password())?))
}

fn permissions(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let is_task = case.id == "TC_2342";
    let message = if is_task {
        let source = source(session, admin, "IT-INTEGRATION-PERMISSIONS")?;
        Some(initial_message(session, admin, &source)?)
    } else {
        None
    };
    let message_id = match &message {
        Some(message) => string(message, "id")?,
        None => ABSENT_FIXTURE_ID,
    };
    let permissions: &[&str] = if is_task { &["integration_error_task:detail"] } else { &["supplier:list"] };
    let (_, token) = operator(session, admin, "integration-limited-operator", permissions)?;
    let result = response(
        case,
        session,
        Some(&token),
        &[
            ("run_id", RUN),
            ("inbox_message_id", message_id),
            ("integration_owner_id", &fixture.maintainer_id),
            ("sales_order_id", DIFF_OBJECT),
        ],
    )?;
    error(&result, "PERMISSION_DENIED", None)?;
    expect_field(&result, "data", &Value::Null)?;
    expect_total(session, admin, if is_task { TASKS } else { DIFF }, 0)
}

fn grant_own_organization(
    session: &TestSession,
    fixture: &SupplierSetup,
    user: &str,
    resource: &str,
    actions: &[&str],
) -> Result<()> {
    let admin = &fixture.admin;
    let path = format!("/admin/person-data-scopes/{user}");
    let policy = call(session, admin, "GET", &path, None)?;
    call(
        session,
        admin,
        "PUT",
        &path,
        Some(&json!({
            "resource":resource,"actions":actions,
            "grants":[{"actions":actions,"terms":[{"scope_type":"organization","target_dimension":"internal_org",
                "target_mode":"own_org","include_descendants":false,"scope_targets":[]}]}],
            "expected_policy_version":policy["policy_version"]
        })),
    )?;
    Ok(())
}

fn outside_scope(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let difference_target = case.id == "TC_2331";
    let resource = if difference_target { "reconciliation_difference" } else { "integration_error_task" };
    let permitted = format!("{resource}:{}", if case.id == "TC_2312" { "list" } else { "detail" });
    let (user, token) = operator(session, admin, "it-integration-outside-scope", &[&permitted])?;
    let organization = call(session, admin, "GET", "/admin/org-units", None)?;
    let new_org = organization_change(
        session,
        admin,
        &organization["version"],
        "it-integration-different-org",
        json!({"operation":"create_unit","name":"集成隔离操作部门","kind":"department"}),
    )?;
    let other = array(&new_org["after"], "units")?
        .iter()
        .find(|unit| unit["name"] == "集成隔离操作部门")
        .ok_or("missing explicitly isolated department")?;
    organization_change(
        session,
        admin,
        &new_org["after"]["version"],
        "it-integration-outside-membership",
        json!({"operation":"transfer_member","user_id":user,"org_unit_id":string(other,"id")?}),
    )?;
    grant_own_organization(
        session,
        &fixture,
        &user,
        resource,
        &[if case.id == "TC_2312" { "list" } else { "detail" }],
    )?;
    let id = if difference_target {
        let row = difference(session, &fixture, DIFF_OBJECT, "it:outside-difference", "amount_mismatch")?;
        let id = string(&row, "id")?.to_owned();
        read_difference(session, admin, &id)?;
        id
    } else {
        let source = source(session, admin, "IT-OUTSIDE-INTEGRATION-SCOPE")?;
        let inbox = initial_message(session, admin, &source)?;
        let row = task(session, admin, string(&inbox, "id")?, &fixture.maintainer_id)?;
        let id = string(&row, "id")?.to_owned();
        require_work_item(session, admin, &id)?;
        id
    };
    let result = response(
        case,
        session,
        Some(&token),
        &[
            ("outside_org_id", fixture.org_id.as_str()),
            ("out_of_scope_error_task_id", id.as_str()),
            ("out_of_scope_difference_id", id.as_str()),
        ],
    )?;
    if case.id == "TC_2312" {
        expect_field(&result["data"], "total", &json!(0))?;
        expect_field(&result["data"], "items", &json!([]))
    } else {
        error(&result, "PERMISSION_DENIED", None)?;
        expect_field(&result, "data", &Value::Null)
    }
}

fn difference(
    session: &TestSession,
    fixture: &SupplierSetup,
    object: &str,
    reference: &str,
    difference_type: &str,
) -> Result<Value> {
    call(
        session,
        &fixture.admin,
        "POST",
        DIFF,
        Some(&json!({"business_object_type":"sales_order","business_object_id":object,
        "difference_type":difference_type,"left_fact_reference":reference,"owner_user_id":fixture.maintainer_id})),
    )
}

fn read_difference(session: &TestSession, admin: &str, id: &str) -> Result<Value> {
    call(session, admin, "GET", &format!("{DIFF}/{id}"), None)
}

fn difference_task(session: &TestSession, admin: &str, id: &str) -> Result<Value> {
    let queue = call(session, admin, "GET", "/admin/work-items?scope=mine&page=1&page_size=10", None)?;
    array(&queue, "items")?
        .iter()
        .find(|row| row["business_object_id"] == id)
        .cloned()
        .ok_or_else(|| "integration difference did not create an accessible work item".into())
}

fn reconciliations(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let reference = format!("it:reconcile:{RUN}");
    let difference_type = "amount_mismatch";
    let original = if matches!(case.id.as_str(), "TC_615" | "TC_622" | "TC_2332" | "TC_2335" | "TC_2347") {
        Some(difference(session, &fixture, DIFF_OBJECT, &reference, difference_type).map_err(|error| {
            format!("CSV_BLOCKED could not register the prerequisite reconciliation difference: {error}")
        })?)
    } else {
        None
    };
    let id = match &original {
        Some(original) => string(original, "id")?,
        None => "",
    };
    let other = if matches!(case.id.as_str(), "TC_615" | "TC_622") {
        Some(difference(
            session,
            &fixture,
            "erp-it-unrelated-reconciliation-object",
            "it:reconcile:unrelated",
            difference_type,
        )?)
    } else {
        None
    };
    let other_id = match &other {
        Some(other) => string(other, "id")?,
        None => "",
    };
    let owner = if case.id == "TC_2329" {
        Some(operator(session, admin, "integration-owner-no-org", &[])?.0)
    } else {
        None
    };
    let alternate = match case.id.as_str() {
        "TC_2326" => Some(
            operator(session, admin, "integration-difference-no-scope", &["reconciliation_difference:list"])?
                .1,
        ),
        "TC_2347" => Some(
            operator(
                session,
                admin,
                "integration-difference-read-only",
                &["reconciliation_difference:list"],
            )?
            .1,
        ),
        _ => None,
    };
    let prior_scope = if case.id == "TC_2325" {
        let first = call(session, admin, "GET", &format!("{DIFF}?page=1&page_size=10"), None)?;
        let version = string(&first, "scope_version")?.to_owned();
        let org = call(session, admin, "GET", "/admin/org-units", None)?;
        organization_change(
            session,
            admin,
            &org["version"],
            "integration-updated-org-for-query",
            json!({"operation":"create_unit","name":"对账范围变更测试部门","kind":"department"}),
        )?;
        Some(version)
    } else {
        None
    };
    let result = response(
        case,
        session,
        Some(alternate.as_deref().unwrap_or(admin)),
        &[
            ("run_id", RUN),
            ("sales_order_id", DIFF_OBJECT),
            ("integration_owner_id", &fixture.maintainer_id),
            ("difference_id", id),
            ("other_difference_id", other_id),
            ("verified_evidence_record_id", ABSENT_FIXTURE_ID),
            ("reason_registry_id", "w29-reconciliation-reasons"),
            ("registered_reason_id", "BUSINESS_CONFIRMED_NO_ERROR"),
            ("owner_without_org_id", owner.as_deref().unwrap_or_default()),
            ("old_integration_scope_version", prior_scope.as_deref().unwrap_or_default()),
        ],
    )?;
    let data = &result["data"];
    match case.id.as_str() {
        "TC_615" => {
            expect_field(data, "total", &json!(1))?;
            expect_field(data, "page", &json!(1))?;
            expect_field(data, "page_size", &json!(10))?;
            string(data, "scope_version")?;
            let [item] = array(data, "items")? else {
                return Err("expected one visible difference for queried sales order".into());
            };
            expect_field(item, "id", &json!(id))
        },
        "TC_619" | "TC_2328" => {
            let id = string(data, "id")?;
            expect_field(data, "business_object_type", &json!("sales_order"))?;
            expect_field(data, "business_object_id", &json!(DIFF_OBJECT))?;
            expect_field(data, "difference_type", &json!("amount"))?;
            let (left, right) = if case.id == "TC_619" {
                (json!(reference), Value::Null)
            } else {
                (Value::Null, json!(format!("it:reconcile:right:{RUN}")))
            };
            expect_field(data, "left_fact_reference", &left)?;
            expect_field(data, "right_fact_reference", &right)?;
            let task = difference_task(session, admin, id)?;
            expect_field(&task, "status", &json!("OPEN"))?;
            expect_field(&task, "owner_user_id", &json!(fixture.maintainer_id))
        },
        "TC_620" => {
            error(&result, "INVALID_REQUEST", Some("business_object_type"))?;
            expect_total(session, admin, DIFF, 0)
        },
        "TC_622" | "TC_2332" | "TC_2335" | "TC_2347" => {
            let code = match case.id.as_str() {
                "TC_622" | "TC_2335" => "INVALID_REQUEST",
                "TC_2332" => "CONFLICT",
                _ => "PERMISSION_DENIED",
            };
            error(&result, code, None)?;
            let result = read_difference(session, admin, id)?;
            expect_field(&result, "version", &json!(0))?;
            expect_field(&result, "resolutions", &json!([]))
        },
        "TC_2325" => error(&result, "DATA_SCOPE_CHANGED", None),
        "TC_2326" => {
            expect_field(data, "total", &json!(0))?;
            expect_field(data, "items", &json!([]))?;
            expect_field(data, "empty_reason", &json!("no_scope"))
        },
        "TC_2327" | "TC_2329" => {
            error(&result, "INVALID_REQUEST", None)?;
            expect_total(session, admin, DIFF, 0)
        },
        _ => unreachable!(),
    }
}

fn difference_evidence(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let row =
        difference(session, &fixture, DIFF_OBJECT, "it:financial-reconciliation-source", "amount_mismatch")?;
    let id = string(&row, "id")?;
    let task = difference_task(session, admin, id)?;
    let work_id = string(&task, "id")?;
    let versions = [
        ("integration_work_item_id", work_id),
        ("task_version", string(&task, "task_version")?),
        ("task_subject_version", string(&task, "subject_version")?),
        ("difference_id", id),
        ("run_id", RUN),
    ];
    if case.id == "TC_617" {
        let queried = call(
            session,
            admin,
            "POST",
            "/admin/integration/task-actions",
            Some(&json!({
                "work_item_id":work_id,"expected_task_version":task["task_version"],"expected_subject_version":task["subject_version"],
                "idempotency_key":"it-difference-original-query",
                "action":{"item_type":"RECONCILIATION_DIFFERENCE","item_id":id,"kind":"QUERY_ORIGINAL_RESULT","operation_id":"it-reconcile-query"}
            })),
        )?;
        expect_field(&queried, "work_item_status", &json!("OPEN"))?;
        let result = response(case, session, Some(admin), &versions)?;
        let data = &result["data"];
        expect_field(data, "business_object_id", &json!(DIFF_OBJECT))?;
        expect_field(data, "left_fact_reference", &json!("it:financial-reconciliation-source"))?;
        expect_field(data, "difference_type", &json!("amount_mismatch"))?;
        expect_field(data, "version", &json!(1))?;
        let [decision] = array(data, "resolutions")? else {
            return Err("expected persisted original query decision".into());
        };
        string(decision, "evidence_reference")?;
        return expect_field(data, "status", &decision["resulting_status"]);
    }
    let original = read_difference(session, admin, id)?;
    let policy = &original["resolution_evidence_policy"];
    expect_field(&policy["key"], "funds_impact", &json!("POTENTIAL"))?;
    check(
        array(policy, "required_evidence_kinds")?.iter().any(|kind| kind == "FINANCIAL_RECONCILIATION"),
        "expected financial reconciliation as a required evidence type",
    )?;
    // The missing evidence type must reject the command before any compensation evidence is dereferenced.
    let evidence = "supplier_refund_fact:it-unread-compensation";
    let bindings = [
        versions.as_slice(),
        &[("financial_difference_kind", "amount_mismatch"), ("compensation_id", evidence)],
    ]
    .concat();
    let result = response(case, session, Some(admin), &bindings)?;
    error(&result, "BUSINESS_RULE_BLOCKED", None)?;
    let unchanged = read_difference(session, admin, id)?;
    expect_field(&unchanged, "version", &json!(0))?;
    expect_field(&unchanged, "resolutions", &json!([]))?;
    expect_field(
        &call(session, admin, "GET", &format!("/admin/work-items/{work_id}"), None)?,
        "status",
        &json!("OPEN"),
    )
}

fn complete_from_inbox(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let source = source(session, admin, "IT-W29-VERIFIED-INBOX")?;
    let original = initial_message(session, admin, &source)?;
    let message_id = string(&original, "id")?;
    let created = task(session, admin, message_id, &fixture.maintainer_id)?;
    let task_id = string(&created, "id")?;
    let processed = call(
        session,
        admin,
        "POST",
        &format!("{INBOX}/{message_id}/result"),
        Some(&json!({"version":original["version"],"outcome":"processed"})),
    )?;
    expect_field(&processed, "status", &json!("processed"))?;
    let detail = require_work_item(session, admin, task_id)?;
    let work_id = string(&detail, "work_item_id")?;
    let work = call(session, admin, "GET", &format!("/admin/work-items/{work_id}"), None)?;
    let verified = format!("inbox_message:{message_id}");
    let result = response(
        case,
        session,
        Some(admin),
        &[
            ("run_id", RUN),
            ("error_task_id", task_id),
            ("integration_work_item_id", work_id),
            ("task_version", string(&work, "task_version")?),
            ("task_subject_version", string(&work, "subject_version")?),
            ("verified_external_result_id", verified.as_str()),
        ],
    )?;
    expect_field(&result["data"], "work_item_status", &json!("COMPLETED"))?;
    let evidence = string(&result["data"], "terminal_evidence_reference")?;
    check(evidence.contains(message_id), "terminal evidence does not identify the processed inbox message")?;
    let finished = call(session, admin, "GET", &format!("{TASKS}/{task_id}"), None)?;
    expect_field(&finished, "status", &json!("resolved"))
}

fn task_actions(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let admin = &fixture.admin;
    let source = source(session, admin, "IT-TASK-ACTION-SOURCE")?;
    let message = initial_message(session, admin, &source)?;
    let created = task(session, admin, string(&message, "id")?, &fixture.maintainer_id)?;
    let id = string(&created, "id")?;
    let detail = require_work_item(session, admin, id)?;
    let work_id = string(&detail, "work_item_id")?;
    let work = call(session, admin, "GET", &format!("/admin/work-items/{work_id}"), None)?;
    let policy = &detail["resolution_evidence_policy"];
    let bindings = [
        ("run_id", RUN),
        ("error_task_id", id),
        ("integration_work_item_id", work_id),
        ("task_version", string(&work, "task_version")?),
        ("task_subject_version", string(&work, "subject_version")?),
        (
            "evidence_policy_id",
            policy["evidence_policy_id"].as_str().unwrap_or("w29-error-terminal-evidence"),
        ),
        ("evidence_policy_error_type", policy["key"]["error_type"].as_str().unwrap_or("transient_failure")),
        ("evidence_policy_funds_impact", policy["key"]["funds_impact"].as_str().unwrap_or("NONE")),
        ("verified_evidence_record_id", ABSENT_FIXTURE_ID),
    ];
    let initial_query = if matches!(case.id.as_str(), "TC_2318" | "TC_2319") {
        let query = json!({"work_item_id":work_id,"expected_task_version":work["task_version"],"expected_subject_version":work["subject_version"],
            "action":{"item_type":"ERROR_TASK","item_id":id,"kind":"QUERY_ORIGINAL_RESULT","operation_id":format!("IT-QUERY-{RUN}")},
            "idempotency_key":format!("IT-TASK-ACTION-{RUN}")});
        Some(call(session, admin, "POST", "/admin/integration/task-actions", Some(&query))?)
    } else {
        None
    };
    let alternate = if matches!(case.id.as_str(), "TC_2343" | "TC_2344") {
        Some(operator(session, admin, "integration-no-action-permission", &["supplier:list"])?.1)
    } else if matches!(case.id.as_str(), "TC_2320" | "TC_2324") {
        let action =
            if case.id == "TC_2320" { "integration_task:process" } else { "integration_task:complete" };
        let (user, token) = operator(
            session,
            admin,
            "integration-not-current-handler",
            &[action, "integration_error_task:detail", "work_item:detail"],
        )?;
        let organization = call(session, admin, "GET", "/admin/org-units", None)?;
        organization_change(
            session,
            admin,
            &organization["version"],
            "it-integration-alternate-handler-membership",
            json!({"operation":"transfer_member","user_id":user,"org_unit_id":fixture.org_id}),
        )?;
        grant_own_organization(session, &fixture, &user, "integration_error_task", &["detail"])?;
        call(session, &token, "GET", &format!("{TASKS}/{id}"), None)?;
        Some(token)
    } else {
        None
    };
    let response = response(case, session, Some(alternate.as_deref().unwrap_or(admin)), &bindings)?;
    let data = &response["data"];
    match case.id.as_str() {
        "TC_611" | "TC_2318" => {
            expect_field(data, "work_item_status", &json!("OPEN"))?;
            check(!data["evidence"].is_null(), "original result lookup omitted evidence")?;
            array(data, "next_allowed_actions")?;
            if let Some(original) = &initial_query {
                expect_field(data, "evidence", &original["evidence"])?;
            }
        },
        "TC_612" | "TC_614" | "TC_2321" | "TC_2323" => error(&response, "INVALID_REQUEST", None)?,
        "TC_2319" => error(&response, "CONFLICT", None)?,
        "TC_2320" | "TC_2324" | "TC_2343" | "TC_2344" => error(&response, "PERMISSION_DENIED", None)?,
        "TC_2353" => error(&response, "BUSINESS_RULE_BLOCKED", None)?,
        _ => unreachable!(),
    }
    let after = call(session, admin, "GET", &format!("/admin/work-items/{work_id}"), None)?;
    expect_field(&after, "status", &json!("OPEN"))?;
    if case.expected_status >= 400 && initial_query.is_none() {
        expect_field(&after, "task_version", &work["task_version"])?;
        expect_field(&after, "subject_version", &work["subject_version"])?;
    }
    Ok(())
}

pub(super) fn cases() -> Vec<RegisteredCase> {
    [
        ("TC_2312", "success=true，使用有功能权限但只有本部门范围的账号，外部组织存在但不在当前范围内，列表为空", outside_scope as crate::spec::ScenarioFn),
        ("TC_2317", "success=false，code=PERMISSION_DENIED，使用有详情操作资格和限定部门范围的后台账号，任务在范围外，未返回详情", outside_scope as crate::spec::ScenarioFn),
        ("TC_2320", "success=false，code=PERMISSION_DENIED，账户具有集成任务办理权限和可见范围，但任务明确指派给其他账号，任务及证据保持", task_actions as crate::spec::ScenarioFn),
        ("TC_2324", "success=false，code=PERMISSION_DENIED，操作者有完成权限及目标可见资格，任务归其他账号办理，未新增终态解决记录", task_actions as crate::spec::ScenarioFn),
        ("TC_2331", "success=false，code=PERMISSION_DENIED，使用有详情权限且仅具有限定部门范围的后台账号，差异在范围外", outside_scope as crate::spec::ScenarioFn),
        ("TC_617", "success=true，返回业务对象、差异事实、证据引用和处理记录，最新决定决定其状态", difference_evidence as crate::spec::ScenarioFn),
        ("TC_2348", "success=true，前置开放错误任务有关联消息、分类为 transient_failure、负责人及证据匹配，返回 COMPLETED 和可追踪的外部结果引用", complete_from_inbox as crate::spec::ScenarioFn),
        ("TC_2350", "success=false，code=BUSINESS_RULE_BLOCKED，预置资金相关差异、开放任务和匹配版本，缺少 FINANCIAL_RECONCILIATION，任务仍开放", difference_evidence as crate::spec::ScenarioFn),
        ("TC_613", "success=true，预置无关联消息但有业务对象、当前办理人有效的开放工作项，匹配第 1 版证据策略和已核验业务对象证据，返回 COMPLETED、解决记录及证据引用", health_recovery_evidence as crate::spec::ScenarioFn),
        ("TC_2322", "success=true，前置同一办理人已对无关联消息的错误任务提交相同命令，返回同 resolution_record_id 及 terminal_evidence_reference", health_recovery_evidence as crate::spec::ScenarioFn),
        ("TC_2349", "success=false，code=CONFLICT，预置当前策略版本 1 且其他字段有效，未完成任务", health_recovery_evidence as crate::spec::ScenarioFn),
        ("TC_611", "success=true，前置可办理任务投影支持查询原结果，使用实际版本和标识，结果返回 evidence、next_allowed_actions 和 work_item_status=OPEN", task_actions as crate::spec::ScenarioFn),
        ("TC_612", "success=false，code=INVALID_REQUEST，任务版本须为大于 0 的十进制字符串", task_actions as crate::spec::ScenarioFn),
        ("TC_614", "success=false，code=INVALID_REQUEST，完成任务必须提供终态证据引用，任务未完成", task_actions as crate::spec::ScenarioFn),
        ("TC_615", "success=true，data.items 仅包含可见且匹配的对账差异，响应包含 scope_version 和分页信息", reconciliations as crate::spec::ScenarioFn),
        ("TC_619", "success=true，前置指定负责人有有效主属组织，返回差异 ID、对象、类型和证据引用，并生成关联正式工作项", reconciliations as crate::spec::ScenarioFn),
        ("TC_620", "success=false，code=INVALID_REQUEST，fieldErrors.business_object_type 提示不能为空", reconciliations as crate::spec::ScenarioFn),
        ("TC_622", "success=false，code=INVALID_REQUEST，提示差异记录与提交内容不一致，未新增决定", reconciliations as crate::spec::ScenarioFn),
        ("TC_2318", "success=true，同一办理人已提交相同强命令，返回原 evidence 和 work_item_status=OPEN，不重复追加证据", task_actions as crate::spec::ScenarioFn),
        ("TC_2319", "success=false，code=CONFLICT，同一人同任务的原命令已成功，未新增动作证据", task_actions as crate::spec::ScenarioFn),
        ("TC_2321", "success=false，code=INVALID_REQUEST，使用当前可办理任务及版本，未提供补偿结果证据，任务仍开放", task_actions as crate::spec::ScenarioFn),
        ("TC_2323", "success=false，code=INVALID_REQUEST，证据策略版本必须大于 0，任务仍开放", task_actions as crate::spec::ScenarioFn),
        ("TC_2325", "success=false，code=DATA_SCOPE_CHANGED，提交上一查询快照的旧范围，列表未交付", reconciliations as crate::spec::ScenarioFn),
        ("TC_2326", "success=true，预置操作者具备列表功能资格而缺少有效角色范围，data.items=[]、total=0、empty_reason=no_scope", reconciliations as crate::spec::ScenarioFn),
        ("TC_2327", "success=false，code=INVALID_REQUEST，前置有效负责人，至少需一侧事实引用，未写入差异和工作项", reconciliations as crate::spec::ScenarioFn),
        ("TC_2328", "success=true，返回右侧引用且左侧为 null，关联正式工作项可读取", reconciliations as crate::spec::ScenarioFn),
        ("TC_2329", "success=false，code=INVALID_REQUEST，负责人无有效内部组织，未登记差异和任务", reconciliations as crate::spec::ScenarioFn),
        ("TC_2335", "success=false，code=INVALID_REQUEST，终态对账证据不能为空，未追加决定", reconciliations as crate::spec::ScenarioFn),
        ("TC_2332", "success=false，code=CONFLICT，使用差异当前经办人及权限，已有关联正式工作项，提示从关联任务继续，未追加决定", reconciliations as crate::spec::ScenarioFn),
        ("TC_2343", "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 integration_task:process，未产生动作记录", task_actions as crate::spec::ScenarioFn),
        ("TC_2344", "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 integration_task:complete，未产生终结记录", task_actions as crate::spec::ScenarioFn),
        ("TC_2347", "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 reconciliation_difference:decide，差异决定序号保持原样", reconciliations as crate::spec::ScenarioFn),
        ("TC_2353", "success=false，code=BUSINESS_RULE_BLOCKED，预置当前仍开放且未明确确认原操作没有结果的可办任务，不重放原请求、不终结任务", task_actions as crate::spec::ScenarioFn),
        ("TC_595", "success=false，code=QUERY_INVALID，不识别该 message_type", inbound as crate::spec::ScenarioFn),
        ("TC_602", "success=true，前置消息版本为 1 且操作者有有效责任组织，data.status=failed，同事务生成对应错误任务和工作项", inbound as crate::spec::ScenarioFn),
        ("TC_605", "success=true，data.items 仅包含可见且匹配的错误任务，返回 scope_version 和分页信息", errors as crate::spec::ScenarioFn),
        ("TC_607", "success=true，返回错误任务事实、关联 work_item_id 和审计历史", errors as crate::spec::ScenarioFn),
        ("TC_609", "success=true，前置消息存在且负责人具有有效主属组织，返回错误分类和关联消息，正式工作项可查", errors as crate::spec::ScenarioFn),
        ("TC_610", "success=false，code=NOT_FOUND，关联入站消息不存在", errors as crate::spec::ScenarioFn),
        ("TC_2310", "success=false，code=CONFLICT，前置消息 version=1 且存在未结束的同类错误任务，消息仍是原状态，错误任务和工作项未重复生成", inbound as crate::spec::ScenarioFn),
        ("TC_2311", "success=true，从同条件的第一页读取有效版本，至少两条记录，第二页的任务 ID 与第一页面不重复", errors as crate::spec::ScenarioFn),
        ("TC_2313", "success=true，前置负责人有有效内部组织，data.business_object_id 匹配，message_id=null，status=pending", errors as crate::spec::ScenarioFn),
        ("TC_2314", "success=false，code=BUSINESS_RULE_BLOCKED，预置有效负责人，缺少标识的领域事实无法登记，工作项未新增", errors as crate::spec::ScenarioFn),
        ("TC_2315", "success=false，code=INVALID_REQUEST，前置负责人是当前无主属关系的后台账号，未登记任务", errors as crate::spec::ScenarioFn),
        ("TC_2316", "success=false，code=CONFLICT，前置相同组合已有未结束任务，任务、工作项和登记审计均不增加", errors as crate::spec::ScenarioFn),
        ("TC_2342", "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 integration_error_task:create，未登记错误任务及工作项", permissions as crate::spec::ScenarioFn),
        ("TC_2346", "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 reconciliation_difference:create，未写入差异或工作项", permissions as crate::spec::ScenarioFn),
    ]
    .into_iter()
    .map(|(id, expected_contract, handler)| RegisteredCase { module: "integration_ops", id, expected_contract, handler: CaseHandler::Scenario(handler) })
    .collect()
}

pub(in crate::cases) struct IntegrationRecovery {
    pub admin: String,
    pub owner: String,
    pub org: String,
    pub connection: String,
    pub evidence: String,
    error_task: String,
    work_item: String,
    work: Value,
    detail: Value,
}

pub(in crate::cases) fn integration_recovery(session: &TestSession) -> Result<IntegrationRecovery> {
    let (fixture, _, connection) = super::callback_catalog::configured_recovery_source(session)?;
    let admin = &fixture.admin;
    let path = format!("/admin/supplier-api-connections/{connection}");
    let probe = |idempotency_key, fails| -> Result<Value> {
        let connection = call(session, admin, "GET", &path, None)?;
        let job = call(
            session,
            admin,
            "POST",
            &format!("{path}/commands"),
            Some(&json!({
                "action":"RUN_HEALTH_CHECK","expected_version":connection["version"],
                "idempotency_key":idempotency_key,"check_type":"AUTHENTICATION"
            })),
        )?;
        session.supplier_catalog_fixture(json!({"operation":"health_authentication",
            "job_id":string(&job,"job_id")?,"fails":fails}))
    };
    let failed = probe("it-w20-original-auth-failure", true)?;
    expect_field(&failed, "status", &json!("FAILED"))?;
    expect_field(&failed, "error_code", &json!("IT_VENDOR_AUTH_SIGNATURE"))?;
    let tasks = call(
        session,
        admin,
        "GET",
        &format!("{TASKS}?business_object_id={connection}&page=1&page_size=10"),
        None,
    )?;
    let [row] = array(&tasks, "items")? else {
        return Err("real authentication failure should register exactly one W20 error".into());
    };
    let id = string(row, "id")?;
    expect_field(row, "error_class", &json!("auth_signature"))?;
    expect_field(row, "message_id", &Value::Null)?;
    let detail = require_work_item(session, admin, id)?;
    let work_id = string(&detail, "work_item_id")?;
    let work = call(session, admin, "GET", &format!("/admin/work-items/{work_id}"), None)?;
    expect_field(&work, "status", &json!("OPEN"))?;
    // Recovery evidence must have a probe start time strictly later than the failed fact's timestamp.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    let failed_at = row["created_at"].as_u64().ok_or("missing authentic W20 failure timestamp")?;
    if now.as_secs() <= failed_at {
        std::thread::sleep(std::time::Duration::from_secs(failed_at + 1).saturating_sub(now));
    }
    let recovered = probe("it-w20-current-config-recovered", false)?;
    expect_field(&recovered, "status", &json!("SUCCEEDED"))?;
    let run = string(&recovered, "run_id")?;
    let reference = format!("supplier_api_health_check_run:{run}");
    let readable = require_work_item(session, admin, id)?;
    check(
        array(&readable, "linked_evidence")?.iter().any(|record| record["record_id"] == reference),
        "production W29 task did not project corroborated current-configuration recovery",
    )?;
    Ok(IntegrationRecovery {
        admin: fixture.admin,
        owner: fixture.maintainer_id,
        org: fixture.org_id,
        connection,
        evidence: reference,
        error_task: id.to_owned(),
        work_item: work_id.to_owned(),
        work,
        detail: readable,
    })
}

fn health_recovery_evidence(case: &Case, session: &TestSession) -> Result<()> {
    let IntegrationRecovery { admin, evidence, error_task: id, work_item: work_id, work, detail, .. } =
        integration_recovery(session)?;
    let admin = &admin;
    let policy = &detail["resolution_evidence_policy"];
    expect_field(policy, "evidence_policy_version", &json!(1))?;
    let vars = [
        ("run_id", RUN),
        ("error_task_id", id.as_str()),
        ("integration_work_item_id", work_id.as_str()),
        ("task_version", string(&work, "task_version")?),
        ("task_subject_version", string(&work, "subject_version")?),
        ("evidence_policy_id", string(policy, "evidence_policy_id")?),
        ("evidence_policy_error_type", string(&policy["key"], "error_type")?),
        ("evidence_policy_funds_impact", string(&policy["key"], "funds_impact")?),
        ("verified_evidence_record_id", evidence.as_str()),
    ];
    let returned = if case.id == "TC_2322" {
        let request: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
        let original = call(session, admin, "POST", case.url.as_str(), Some(&request))?;
        expect_field(&original, "work_item_status", &json!("COMPLETED"))?;
        let old = response(case, session, Some(admin), &vars)?;
        expect_field(&old["data"], "resolution_record_id", &original["resolution_record_id"])?;
        expect_field(&old["data"], "terminal_evidence_reference", &original["terminal_evidence_reference"])?;
        old
    } else {
        response(case, session, Some(admin), &vars)?
    };
    let final_task = call(session, admin, "GET", &format!("/admin/work-items/{work_id}"), None)?;
    if case.id == "TC_2349" {
        error(&returned, "CONFLICT", None)?;
        expect_field(&final_task, "status", &json!("OPEN"))
    } else {
        expect_field(&returned["data"], "work_item_status", &json!("COMPLETED"))?;
        string(&returned["data"], "resolution_record_id")?;
        let run = evidence.strip_prefix("supplier_api_health_check_run:").ok_or("missing health run ID")?;
        check(
            string(&returned["data"], "terminal_evidence_reference")?.contains(run),
            "terminal evidence should identify the actual successful authentication run",
        )?;
        expect_field(&final_task, "status", &json!("COMPLETED"))
    }
}
