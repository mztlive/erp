use super::*;
use crate::cases::commerce::fixtures::SalesFixture;
use crate::spec::ABSENT_FIXTURE_ID;

const GRANTS: &str = "/admin/resource-grants";
const ORDER_NO: &str = "ERP-IT-MANUAL-GRANT-SALE";
const COMMAND: &str = "IT-GRANT-identity";
const REASON: &str = "测试指定记录读取授权";

pub(super) fn manual(case: &Case, session: &TestSession) -> Result<()> {
    let sale = SalesFixture::new(session)?;
    let root = &sale.base.token;
    let (user, _) = provision(
        session,
        root,
        TEST_ACCOUNT,
        TEST_PASSWORD,
        &["sales_order:list", "sales_order:detail"],
        &[],
    )?;
    let recipient = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    let order = sale.create_draft(ORDER_NO, 2)?;
    let id = text(&order, "id")?;
    let query = format!("{GRANTS}/sources?recipient={user}");
    let key = source_key(&user, COMMAND);
    let initial_status = inaccessible_sale(session, &recipient, id)?;
    if case.id == "TC_1627" {
        let caller = provision(session, root, "it-manual-grant-denied", TEST_PASSWORD, &["admin:list"], &[])?;
        let token = session.login("it-manual-grant-denied", TEST_PASSWORD)?;
        expect_field(&get_data(session, &token, "/account/profile")?, "userid", &json!(caller.0))?;
        let denied = exercise(
            case,
            session,
            Some(&token),
            &[("run_id", "identity"), ("recipient_account_id", &user), ("sales_order_id", id)],
        )?;
        failed(&denied, "PERMISSION_DENIED")?;
        ensure(sources(session, root, &query)?.is_empty(), "denied request created a grant source")?;
        return inaccessible_sale(session, &recipient, id).map(|_| ());
    }
    if case.id == "TC_1612" {
        for number in 0..101 {
            let receipt = grant(session, root, &user, id, &format!("IT-GRANT-page-{number:03}"))?;
            expect_field(&receipt, "version", &json!(1))?;
        }
        let first = get_data(session, root, &query)?;
        let first_ids = array(&first, "items")?
            .iter()
            .map(|row| text(&row["key"], "business_id"))
            .collect::<Result<std::collections::BTreeSet<_>>>()?;
        ensure(first_ids.len() == 100, "grant source first page did not contain 100 unique sources")?;
        let cursor = encode_query(text(&first, "next_cursor")?);
        let response = exercise(
            case,
            session,
            Some(root),
            &[("recipient_account_id", &user), ("encoded_grant_sources_cursor", &cursor)],
        )?;
        ok(&response)?;
        let [last] = array(&response["data"], "items")? else {
            return Err("expected one source on the final page".into());
        };
        let last_id = text(&last["key"], "business_id")?;
        ensure(!first_ids.contains(last_id), "grant source pages contain a duplicate")?;
        return expect_field(&response["data"], "next_cursor", &Value::Null);
    }
    let second_id = if case.id == "TC_1607" {
        text(&sale.create_draft("ERP-IT-OTHER-MANUAL-GRANT", 1)?, "id")?.to_owned()
    } else {
        String::new()
    };
    let before = if matches!(case.id.as_str(), "TC_045" | "TC_047" | "TC_050" | "TC_1607" | "TC_1611") {
        let original = grant(session, root, &user, id, COMMAND)?;
        assert_source(&original, &key, id, 1, false)?;
        if matches!(case.id.as_str(), "TC_050" | "TC_1611") {
            let removed = session.request(
                "POST",
                &format!("{GRANTS}/revoke"),
                Some(root),
                Some(&json!({
                    "source":key, "expected_version":1, "reason":"前置测试人工授权撤销",
                })),
                200,
            )?;
            ok(&removed)?;
            assert_source(&removed["data"], &key, id, 2, true)?;
            Some(removed["data"].clone())
        } else {
            Some(original)
        }
    } else {
        None
    };
    if case.id == "TC_1608" {
        ok(&session.request(
            "PUT",
            &format!("/admin/admins/{user}"),
            Some(root),
            Some(&json!({"status":"suspended"})),
            200,
        )?)?;
    }
    let audit_filter = format!("/admin/audit-events?object_id={COMMAND}&page_size=20");
    let before_audit = get_data(session, root, &audit_filter)?;
    let response = exercise(
        case,
        session,
        Some(root),
        &[
            ("run_id", "identity"),
            ("recipient_account_id", &user),
            ("disabled_account_id", &user),
            ("sales_order_id", id),
            ("another_sales_order_id", &second_id),
            ("missing_grant_command_id", "IT-GRANT-absent"),
        ],
    )?;
    match case.id.as_str() {
        "TC_044" | "TC_045" | "TC_1609" => {
            ok(&response)?;
            assert_source(&response["data"], &key, id, 1, false)?;
            let stored = sources(session, root, &query)?;
            let [record] = stored.as_slice() else {
                return Err("expected one saved manual grant source".into());
            };
            assert_source(record, &key, id, 1, false)?;
            if case.id == "TC_045" {
                ensure(
                    response["data"] == *before.as_ref().ok_or("missing original manual grant")?,
                    "identical manual grant changed its receipt",
                )?;
            }
            readable_sale(session, &recipient, id)?;
            if case.id == "TC_044" {
                ensure(
                    initial_status == 404,
                    &format!("ungranted sale detail should return HTTP 404, got {initial_status}"),
                )?;
            }
            Ok(())
        },
        "TC_047" => {
            ok(&response)?;
            let [record] = array(&response["data"], "items")? else {
                return Err("expected one managed source on this page".into());
            };
            assert_source(record, &key, id, 1, false)?;
            expect_field(&response["data"], "next_cursor", &Value::Null)
        },
        "TC_046" | "TC_050" | "TC_1607" | "TC_1608" | "TC_1610" | "TC_1611" => {
            let code = match case.id.as_str() {
                "TC_046" => "BUSINESS_RULE_BLOCKED",
                "TC_1608" => "INVALID_REQUEST",
                "TC_1610" => "NOT_FOUND",
                _ => "CONFLICT",
            };
            failed(&response, code)?;
            if case.id == "TC_046" {
                ensure(
                    text(&response, "errorMessage")?.contains("原因"),
                    "missing reason error did not identify the management reason",
                )?;
            }
            let saved = sources(session, root, &query)?;
            match before {
                Some(original) => {
                    ensure(saved == vec![original], "rejected command changed its existing grant source")?
                },
                None => ensure(saved.is_empty(), "rejected command persisted a grant source")?,
            }
            if matches!(case.id.as_str(), "TC_1607" | "TC_1610") {
                ensure(
                    get_data(session, root, &audit_filter)?["items"] == before_audit["items"],
                    "rejected grant command changed the audit history",
                )?;
            }
            if case.id == "TC_1607" {
                readable_sale(session, &recipient, id)?;
            } else if case.id != "TC_1608" {
                inaccessible_sale(session, &recipient, id)?;
            }
            Ok(())
        },
        id => Err(format!("unrecognized grant case {id}").into()),
    }
}

fn sources(session: &TestSession, auth: &str, path: &str) -> Result<Vec<Value>> {
    Ok(array(&get_data(session, auth, path)?, "items")?.to_vec())
}

fn source_key(user: &str, command: &str) -> Value {
    json!({"rule":"manual", "business_type":"manual", "business_id":command, "recipient":user})
}

fn grant(session: &TestSession, root: &str, user: &str, id: &str, command: &str) -> Result<Value> {
    let response = session.request("POST", GRANTS, Some(root), Some(&json!({
        "command_id":command, "recipient":user, "targets":[{"resource":"sales_order", "id":id}], "reason":REASON,
    })), 200)?;
    ok(&response)?;
    Ok(response["data"].clone())
}

fn assert_source(source: &Value, key: &Value, order: &str, version: u64, terminated: bool) -> Result<()> {
    expect_field(source, "key", key)?;
    expect_field(source, "version", &json!(version))?;
    expect_field(source, "terminated", &json!(terminated))?;
    if !terminated {
        expect_field(source, "targets", &json!([{"resource":"sales_order", "id":order}]))?;
    }
    Ok(())
}

fn readable_sale(session: &TestSession, token: &str, id: &str) -> Result<()> {
    let list = get_data(session, token, &format!("/admin/sales-orders?order_no={ORDER_NO}"))?;
    expect_field(&list, "total", &json!(1))?;
    let [item] = array(&list, "items")? else { return Err("expected precisely one granted sale".into()) };
    expect_field(item, "id", &json!(id))?;
    let detail = get_data(session, token, &format!("/admin/sales-orders/{id}"))?;
    expect_field(&detail, "id", &json!(id))
}

fn inaccessible_sale(session: &TestSession, token: &str, id: &str) -> Result<u16> {
    let list = get_data(session, token, &format!("/admin/sales-orders?order_no={ORDER_NO}"))?;
    expect_field(&list, "total", &json!(0))?;
    expect_field(&list, "items", &json!([]))?;
    let authorization = format!("Bearer {token}");
    let detail = session.send(
        "GET",
        &format!("/admin/sales-orders/{id}"),
        &[("Authorization", &authorization)],
        None,
    )?;
    let code = match detail.status {
        403 => "PERMISSION_DENIED",
        404 => "NOT_FOUND",
        status => return Err(format!("ungranted sale detail gave HTTP {status}").into()),
    };
    let body = detail.json()?;
    failed(&body, code)?;
    expect_field(&body, "data", &Value::Null)?;
    Ok(detail.status)
}

fn encode_query(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

pub(super) fn permissions(case: &Case, session: &TestSession) -> Result<()> {
    let root = session.login_admin()?;
    let permissions = if case.id == "TC_1625" {
        &[
            "authorization_policy:preview",
            "org_unit:manage",
            "admin:list",
            "role:list",
            "role:create",
            "role:update",
            "data_scope:list",
        ][..]
    } else {
        &["admin:list"][..]
    };
    let (actor_id, _) = provision(session, &root, TEST_ACCOUNT, TEST_PASSWORD, permissions, &[])?;
    let actor = session.login(TEST_ACCOUNT, TEST_PASSWORD)?;
    expect_field(&get_data(session, &actor, "/account/profile")?, "userid", &json!(actor_id))?;
    let response = match case.id.as_str() {
        "TC_1620" => {
            let (target, _) = provision(session, &root, "it-procurement-target", TEST_PASSWORD, &[], &[])?;
            let qualification = session.request(
                "PUT",
                &format!("/admin/person-query-qualifications/procurement/{target}"),
                Some(&root),
                Some(&json!({
                    "status":"active", "reason":"测试真实采购人员权限拒绝",
                })),
                200,
            )?;
            ok(&qualification)?;
            exercise(case, session, Some(&actor), &[("procurement_account_id", &target)])?
        },
        "TC_1622" => {
            let sale = SalesFixture::new(session)?;
            let order = sale.create_draft("ERP-IT-ACCESS-CHECK-SALE", 2)?;
            exercise(
                case,
                session,
                Some(&actor),
                &[("sales_account_id", &sale.base.account), ("sales_order_id", text(&order, "id")?)],
            )?
        },
        "TC_1625" => {
            let document = json!({"version":"1.0", "roles":[{
                "id":"policy-it-scope-denied", "name":"测试权限角色", "mode":"merge", "permissions":["sales_order:list"],
            }], "bindings":[], "data_scopes":[]});
            let preview = session.request(
                "POST",
                "/admin/authorization-policies/preview",
                Some(&root),
                Some(&document),
                200,
            )?;
            ok(&preview)?;
            let review = &preview["data"];
            let vars = [("run_id", "scope-denied"), ("policy_review_hash", text(review, "review_hash")?)];
            let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
            payload["expected_policy_version"] = review["policy_version"].clone();
            let roles = get_array(session, &root, "/admin/roles")?;
            let bindings = get_array(session, &root, "/admin/admins")?;
            let response = session.request(
                &case.method,
                &case.url,
                Some(&actor),
                Some(&payload),
                case.expected_status,
            )?;
            ensure(
                get_array(session, &root, "/admin/roles")? == roles,
                "denied application changed direct roles",
            )?;
            ensure(
                get_array(session, &root, "/admin/admins")? == bindings,
                "denied application changed account role bindings",
            )?;
            response
        },
        "TC_1626" => {
            let selected = create_role(session, &root, "授权导出测试角色", &["sales_order:list"], &[])?;
            exercise(case, session, Some(&actor), &[("exportable_role_id", &selected)])?
        },
        _ => exercise(
            case,
            session,
            Some(&actor),
            &[("run_id", "scope-denied"), ("missing_audit_event_id", ABSENT_FIXTURE_ID)],
        )?,
    };
    failed(&response, "PERMISSION_DENIED")?;
    expect_field(&response, "data", &Value::Null)
}

pub(super) fn independent_sources(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let root = &sales.base.token;
    sales.configure_approval()?;
    let (recipient, _) = provision(
        session,
        root,
        "it-grant-existing-approver",
        TEST_PASSWORD,
        &[
            "sales_order:list",
            "sales_order:detail",
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:list",
            "work_item:detail",
        ],
        &[],
    )?;
    let viewer = session.login("it-grant-existing-approver", TEST_PASSWORD)?;
    let definition = definitions::draft(session, root, "sales_order", "it-independent-sales-source")?;
    let nodes = definitions::save_nodes(
        session,
        root,
        &definition,
        "it-independent-sales-nodes",
        json!([definitions::node("核对独立授予来源", 1, &recipient)]),
        None,
    )?;
    definitions::publish(session, root, &nodes, "it-publish-independent-sales-source")?;
    let order = sales.create_draft(ORDER_NO, 2)?;
    let id = text(&order, "id")?;
    inaccessible_sale(session, &viewer, id)?;
    let manual_key = source_key(&recipient, COMMAND);
    assert_source(&grant(session, root, &recipient, id, COMMAND)?, &manual_key, id, 1, false)?;
    let instance = start_sales_approval(&sales, &order, "it-submit-independent-source")?;
    let formal_key = json!({"rule":"sales_order_approval_assigned","business_type":"approval_instance","business_id":instance,"recipient":recipient});
    let source_path = format!("{GRANTS}/sources?recipient={recipient}");
    let initial = sources(session, root, &source_path)?;
    ensure(
        initial.len() == 2,
        &format!("expected the manual and approval-assignment sources only: {initial:?}"),
    )?;
    let approval = by_key(&initial, &formal_key)?;
    assert_source(approval, &formal_key, id, 1, false)?;
    readable_sale(session, &viewer, id)?;
    let fields = [
        ("recipient_account_id", recipient.as_str()),
        ("approval_instance_id", instance.as_str()),
        ("run_id", "identity"),
    ];
    if case.id == "TC_049" {
        let removed = exercise(case, session, Some(root), &fields)?;
        ok(&removed)?;
        assert_source(&removed["data"], &manual_key, id, 2, true)?;
        let after = sources(session, root, &source_path)?;
        ensure(
            by_key(&after, &formal_key)? == approval,
            "manual revocation changed the independent approval source",
        )?;
        return readable_sale(session, &viewer, id);
    }
    revoke_source(session, root, &manual_key, id)?;
    readable_sale(session, &viewer, id)?;
    if case.id == "TC_3492" {
        let removed = exercise(case, session, Some(root), &fields)?;
        ok(&removed)?;
        assert_source(&removed["data"], &formal_key, id, 2, true)?;
    } else {
        revoke_source(session, root, &formal_key, id)?;
        let comparator = sales.create_draft("ERP-IT-CONTROL-APPROVAL-GRANT", 2)?;
        let comparator = start_sales_approval(&sales, &comparator, "it-start-comparison-source")?;
        let compare_key = json!({"rule":"sales_order_approval_assigned","business_type":"approval_instance","business_id":comparator,"recipient":recipient});
        let before = sources(session, root, &source_path)?;
        let control = by_key(&before, &compare_key)?;
        expect_field(control, "terminated", &json!(false))?;
        let reply = exercise(case, session, Some(root), &fields)?;
        ok(&reply)?;
        ensure(
            reply["data"].as_str().is_some_and(|cursor| !cursor.is_empty()),
            &format!("expected target recompute cursor: {reply}"),
        )?;
        ensure(session.tick_resource_grants()?, "worker did not consume the requeued target event")?;
        ensure(!session.tick_resource_grants()?, "exact source recompute also requeued an unrelated event")?;
        let after = sources(session, root, &source_path)?;
        ensure(
            by_key(&after, &compare_key)? == control,
            "target recompute changed the unrelated approval source",
        )?;
        expect_field(by_key(&after, &formal_key)?, "terminated", &json!(true))?;
    }
    let status = inaccessible_sale(session, &viewer, id)?;
    ensure(status == 404, &format!("revoked sale details should return HTTP 404, got {status}"))
}

fn start_sales_approval(sales: &SalesFixture<'_>, draft: &Value, key: &str) -> Result<String> {
    let id = text(draft, "id")?;
    let version = match draft["version"].as_u64() {
        Some(version) => version,
        None => text(draft, "version")?.parse()?,
    };
    sales.base.request("POST", &format!("/admin/sales-orders/{id}/submit"), Some(&json!({
        "version":version,"idempotency_key":key,"draft":sales.editable_draft(2),"customer_id":sales.base.customer_id,
    })))?;
    sales.base.drain_resource_grants()?;
    let approvals = sales.base.request(
        "GET",
        "/admin/approval-instances?view=started&document_type=sales_order&limit=20",
        None,
    )?;
    let instance = find(array(&approvals, "items")?, "document_id", id)?;
    Ok(text(instance, "instance_id")?.to_owned())
}

fn by_key<'a>(sources: &'a [Value], key: &Value) -> Result<&'a Value> {
    sources
        .iter()
        .find(|source| source["key"] == *key)
        .ok_or_else(|| format!("grant source key {key} absent from {sources:?}").into())
}

fn revoke_source(session: &TestSession, root: &str, key: &Value, order_id: &str) -> Result<()> {
    let response = session.request(
        "POST",
        &format!("{GRANTS}/revoke"),
        Some(root),
        Some(&json!({
            "source":key,"expected_version":1,"reason":"撤销本轮指定读取来源",
        })),
        200,
    )?;
    ok(&response)?;
    assert_source(&response["data"], key, order_id, 2, true)
}
