use super::*;
use crate::cases::inventory::Stock;
use crate::spec::ABSENT_FIXTURE_ID;

const INBOX: &str = "/account/approval-copies";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let login = "erp-it-copy-recipient";
    let other_login = "erp-it-other-copy-recipient";
    let (recipient, _) = provision(session, &stock.admin, login, TEST_PASSWORD, &[], &[])?;
    let (other_id, _) = provision(session, &stock.admin, other_login, TEST_PASSWORD, &[], &[])?;
    let third_login = "erp-it-non-copy-recipient";
    let (third_id, _) = provision(session, &stock.admin, third_login, TEST_PASSWORD, &[], &[])?;
    if case.id == "TC_1709" {
        crate::cases::finance::assign_home_department(session, &stock.admin, &recipient)?;
        crate::cases::finance::assign_home_department(session, &stock.admin, &third_id)?;
    }
    let recipient_token = session.login(login, TEST_PASSWORD)?;
    let other_token = session.login(other_login, TEST_PASSWORD)?;
    let third_token = session.login(third_login, TEST_PASSWORD)?;
    let approver = definitions::create_approver(session, &stock.admin, TEST_ACCOUNT)?;
    let draft = definitions::draft(session, &stock.admin, "stock_adjustment", "erp-it-copy-definition")?;
    let config = definitions::save_nodes(
        session,
        &stock.admin,
        &draft,
        "erp-it-copy-nodes",
        json!([definitions::node("库存抄送审批", 1, &approver)]),
        Some(json!([{"trigger":"STARTED","recipient_user_ids":[recipient,other_id]}])),
    )?;
    definitions::publish(session, &stock.admin, &config, "erp-it-copy-publish")?;

    let mut instances = Vec::new();
    let count = if matches!(case.id.as_str(), "TC_080" | "TC_085") { 2 } else { 1 };
    for number in 0..count {
        let draft = stock.draft(&format!("ERP-IT-COPY-{number}"), 1)?;
        let started = stock.submit(&draft, &format!("erp-it-copy-submit-{number}"))?;
        instances.push(text(&started["approval"]["instance"], "id")?.to_owned());
    }
    let before = get_data(session, &recipient_token, INBOX)?;
    let items = array(&before, "items")?;
    ensure(items.len() == count, "expected one copy receipt per submitted approval for the recipient")?;
    for receipt in items {
        expect_field(receipt, "document_type", &json!("stock_adjustment"))?;
        expect_field(receipt, "recipient_user_id", &json!(recipient))?;
        expect_field(receipt, "read_at", &Value::Null)?;
    }
    let id = text(&items[0], "id")?;
    let second = items.get(1).map(|row| text(row, "id")).transpose()?.unwrap_or(ABSENT_FIXTURE_ID);
    let other_before = get_data(session, &other_token, INBOX)?;
    let other_items = array(&other_before, "items")?;
    ensure(other_items.len() == count, "second recipient did not receive their own copies")?;
    let fields = [
        ("copy_receipt_id", id),
        ("second_copy_receipt_id", second),
        ("another_recipient_copy_id", id),
        ("missing_copy_file_id", ABSENT_FIXTURE_ID),
        ("instance_id", instances[0].as_str()),
    ];

    if matches!(case.id.as_str(), "TC_080" | "TC_086") {
        mark_first_read(session, &recipient_token, id)?;
    }
    match case.id.as_str() {
        "TC_080" | "TC_082" | "TC_085" | "TC_086" | "TC_1705" | "TC_115" => {
            let token = if case.id == "TC_115" { &stock.admin } else { &recipient_token };
            let body = approvals::private_response(case, session, token, &fields)?;
            let data = &body["data"];
            match case.id.as_str() {
                "TC_080" => {
                    let [item] = array(data, "items")? else { return Err("expected one unread copy".into()) };
                    expect_field(item, "id", &json!(second))?;
                    expect_field(item, "recipient_user_id", &json!(recipient))?;
                    expect_field(data, "total", &json!(1))?;
                    expect_field(data, "unread_count", &json!(1))?;
                    expect_field(&data["document_type_counts"], "stock_adjustment", &json!(1))
                },
                "TC_082" => {
                    expect_field(&data["receipt"], "id", &json!(id))?;
                    expect_field(&data["receipt"], "read_at", &Value::Null)?;
                    expect_field(data, "instance_status", &json!("RUNNING"))?;
                    ensure(
                        data["materials"].to_string().contains("ERP-IT-COPY-0"),
                        "copy materials omitted frozen document",
                    )?;
                    ensure(!array(&data["history"], "items")?.is_empty(), "copy lacks execution history")?;
                    expect_field(
                        &get_data(session, &recipient_token, INBOX)?["items"][0],
                        "read_at",
                        &Value::Null,
                    )
                },
                "TC_085" | "TC_086" => {
                    expect_field(&body, "data", &json!(if case.id == "TC_085" { 2 } else { 0 }))?;
                    let page = get_data(session, &recipient_token, INBOX)?;
                    expect_field(&page, "unread_count", &json!(0))?;
                    ensure(
                        array(&page, "items")?.iter().all(|item| !item["read_at"].is_null()),
                        "copies were not marked read",
                    )?;
                    ensure(
                        get_data(session, &other_token, INBOX)? == other_before,
                        "marking read changed the other recipient",
                    )
                },
                "TC_1705" => {
                    expect_field(data, "items", &json!([]))?;
                    expect_field(data, "total", &json!(count))
                },
                "TC_115" => {
                    let receipts = array(data, "items")?;
                    ensure(
                        receipts.len() == 2 && receipts.iter().all(|row| row["instance_id"] == instances[0]),
                        "copy history did not return both recipients on the exact instance",
                    )?;
                    find(receipts, "recipient_user_id", &recipient)?;
                    find(receipts, "recipient_user_id", &other_id)?;
                    ensure(data.get("next_cursor").is_some(), "copy history lacks cursor metadata")
                },
                _ => unreachable!(),
            }
        },
        "TC_1709" | "TC_1710" | "TC_1711" | "TC_1713" => {
            if case.id == "TC_1710" {
                let readable = get_data(session, &recipient_token, &format!("{INBOX}/{id}"))?;
                expect_field(&readable["receipt"], "id", &json!(id))?;
                session.change_approval_history_fixture("remove_owned_copy_snapshot", id, &recipient)?;
            }
            let baseline = if case.id == "TC_1710" {
                get_data(session, &recipient_token, INBOX)?
            } else {
                before.clone()
            };
            let token = if case.id == "TC_1709" { &third_token } else { &recipient_token };
            let body = exercise(case, session, Some(token), &fields)?;
            failed(&body, if case.id == "TC_1711" { "INVALID_REQUEST" } else { "NOT_FOUND" })?;
            expect_field(&body, "data", &Value::Null)?;
            ensure(
                get_data(session, &recipient_token, INBOX)? == baseline,
                "rejected copy request changed recipient state",
            )
        },
        _ => unreachable!(),
    }
}

fn mark_first_read(session: &TestSession, token: &str, id: &str) -> Result<()> {
    let body =
        session.request("POST", &format!("{INBOX}/read"), Some(token), Some(&json!({"ids":[id]})), 200)?;
    ok(&body)?;
    expect_field(&body, "data", &json!(1))
}

pub(super) fn filters(case: &Case, session: &TestSession) -> Result<()> {
    use crate::cases::commerce::fixtures::{SALES_PATH, SalesFixture};

    let stock = Stock::new(session)?;
    let admin = &stock.admin;
    let (recipient, _) = provision(session, admin, "it-copy-filter-recipient", TEST_PASSWORD, &[], &[])?;
    let token = session.login("it-copy-filter-recipient", TEST_PASSWORD)?;
    let stock_approver = definitions::create_approver(session, admin, "it-copy-filter-stock")?;
    let draft = definitions::draft(session, admin, "stock_adjustment", "it-copy-filter-stock-def")?;
    let ready = definitions::save_nodes(
        session,
        admin,
        &draft,
        "it-copy-filter-stock-nodes",
        json!([definitions::node("库存事件抄送", 1, &stock_approver)]),
        Some(json!([{"trigger":"STARTED", "recipient_user_ids":[recipient]}])),
    )?;
    definitions::publish(session, admin, &ready, "it-copy-filter-stock-publish")?;
    let mut marked = Vec::new();
    for label in ["IT-COPY-TARGET-READ", "IT-COPY-TARGET-UNREAD", "IT-COPY-DIFFERENT-READ"] {
        let draft = stock.draft(label, 1)?;
        let started = stock.submit(&draft, &format!("it-register-{label}"))?;
        let page = get_data(session, &token, INBOX)?;
        let row = find(array(&page, "items")?, "instance_id", text(&started["approval"]["instance"], "id")?)?;
        let id = text(row, "id")?;
        if !label.ends_with("UNREAD") {
            mark_first_read(session, &token, id)?;
            marked.push(id.to_owned());
        }
    }
    let sales = SalesFixture::new(session)?;
    let default = sales.configure_approval()?;
    let profile = get_data(session, default, "/account/profile")?;
    let draft = definitions::draft(session, admin, "sales_order", "it-copy-filter-sale-def")?;
    let ready = definitions::save_nodes(
        session,
        admin,
        &draft,
        "it-copy-filter-sale-nodes",
        json!([definitions::node("销售事件抄送", 1, text(&profile, "userid")?)]),
        Some(json!([{"trigger":"STARTED", "recipient_user_ids":[recipient]}])),
    )?;
    definitions::publish(session, admin, &ready, "it-copy-filter-sale-publish")?;
    let sale = sales.create_draft("IT-COPY-TARGET-SALE", 2)?;
    let id = text(&sale, "id")?;
    let version = match sale["version"].as_u64() {
        Some(version) => version,
        None => text(&sale, "version")?.parse::<u64>()?,
    };
    sales.base.request("POST", &format!("{SALES_PATH}/{id}/submit"), Some(&json!({
        "version":version, "idempotency_key":"it-copy-filter-sale-submit", "draft":sales.editable_draft(2),
        "customer_id":sales.base.customer_id,
    })))?;
    let unfiltered = get_data(session, &token, INBOX)?;
    expect_field(&unfiltered, "total", &json!(4))?;
    let sale_receipt = find(array(&unfiltered, "items")?, "document_type", "sales_order")?;
    mark_first_read(session, &token, text(sale_receipt, "id")?)?;
    let response = approvals::private_response(
        case,
        session,
        &token,
        &[("document_type", "stock_adjustment"), ("copy_search_text", "IT-COPY-TARGET")],
    )?;
    let data = &response["data"];
    expect_field(data, "total", &json!(1))?;
    let [matching] = array(data, "items")? else {
        return Err("expected only the read stock copy matching the keyword".into());
    };
    expect_field(matching, "id", &json!(marked[0]))?;
    expect_field(matching, "recipient_user_id", &json!(recipient))?;
    ensure(!matching["read_at"].is_null(), "copy filter yielded an unread record")
}

pub(super) fn history_page(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session)?;
    let admin = &stock.admin;
    let (recipient, _) = provision(session, admin, "it-copy-history-recipient", TEST_PASSWORD, &[], &[])?;
    let token = session.login("it-copy-history-recipient", TEST_PASSWORD)?;
    let mut approvers = Vec::new();
    let mut nodes = Vec::new();
    for sequence in 1..=4 {
        let login = format!("it-copy-history-approver-{sequence}");
        let id = definitions::create_approver(session, admin, &login)?;
        stock.set_scope(&id, "stock_adjustment", "detail", &[&stock.warehouse])?;
        approvers.push(session.login(&login, TEST_PASSWORD)?);
        nodes.push(definitions::node(&format!("历史节点 {sequence}"), sequence, &id));
    }
    let definition = definitions::draft(session, admin, "stock_adjustment", "it-copy-history-definition")?;
    let ready = definitions::save_nodes(
        session,
        admin,
        &definition,
        "it-copy-history-nodes",
        json!(nodes),
        Some(json!([{"trigger":"STARTED", "recipient_user_ids":[recipient]}])),
    )?;
    definitions::publish(session, admin, &ready, "it-copy-history-publish")?;
    let draft = stock.draft("IT-COPY-PAGINATED-HISTORY", 1)?;
    let id = text(&draft["adjustment"], "id")?;
    let mut current = stock.submit(&draft, "it-copy-history-submission")?;
    for (index, actor) in approvers.iter().enumerate() {
        stock.decide(
            actor,
            &current,
            "APPROVE",
            "核对历史分页的审批决定",
            &format!("it-copy-history-decision-{index}"),
        )?;
        current = stock.detail(id)?;
    }
    let inbox = get_data(session, &token, INBOX)?;
    let [row] = array(&inbox, "items")? else {
        return Err("expected one copy of the fully executed history".into());
    };
    let receipt = text(row, "id")?;
    let full = get_data(session, &token, &format!("{INBOX}/{receipt}"))?;
    expect_field(&full, "instance_status", &json!("APPROVED"))?;
    let rows = array(&full["history"], "items")?;
    ensure(rows.len() == 4, &format!("expected four executed nodes: {rows:?}"))?;
    for (index, execution) in rows.iter().enumerate() {
        expect_field(execution, "execution_no", &json!(index + 1))?;
        expect_field(execution, "result", &json!("APPROVED"))?;
    }
    let response = approvals::private_response(case, session, &token, &[("copy_receipt_id", receipt)])?;
    let page = &response["data"];
    expect_field(page, "materials", &full["materials"])?;
    expect_field(page, "receipt", &full["receipt"])?;
    expect_field(&page["history"], "items", &json!(rows[2..]))
}
