use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::{NotificationEvent, NotificationStream, TestSession};
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, ScenarioFn, expect_field};

use super::baseline::AdminClient;
use super::commerce::fixtures::CommerceFixture;
use super::operations_input::failure;

const DEMO: &str = "/admin/demo-master-data";
const FOUNDATION: &str = "/admin/demo-master-data/foundation";
const NOTIFICATIONS: &str = "/account/notifications";
const APPROVAL_VERSIONS: &str = "/admin/approval-processes/sales_order/versions";
const SURFACES: &[&str] = &[
    "/admin/admins?page_size=100",
    "/admin/procurement-responsibility-rules?page_size=100",
    "/admin/finance-responsibility-rules?page_size=100",
];

pub fn cases() -> Vec<RegisteredCase> {
    let mut cases = registered("demo_master_data", DEMO_CASES, demo);
    cases.extend(registered("notifications", NOTIFICATION_CASES, notifications));
    cases
}

fn registered(
    module: &'static str,
    entries: &[(&'static str, &'static str)],
    handler: ScenarioFn,
) -> Vec<RegisteredCase> {
    entries
        .iter()
        .map(|&(id, expected_contract)| RegisteredCase {
            module,
            id,
            expected_contract,
            handler: CaseHandler::Scenario(handler),
        })
        .collect()
}

fn demo(case: &Case, session: &TestSession) -> Result<()> {
    session
        .enable_demo_master_data()
        .map_err(|error| format!("CSV_BLOCKED enabled demo fixture: {error}"))?;
    let admin = AdminClient::login(session)?;
    let initial = admin.get(DEMO)?;
    expect_field(&initial, "enabled", &json!(true))?;
    match case.id.as_str() {
        "TC_455" => {
            let status = &admin.exercise(case, &[])?["data"];
            expect_field(status, "enabled", &json!(true))?;
            for group in ["planned", "active", "removed"] {
                for entity in ["unit", "brand", "category", "warehouse", "customer", "supplier", "product"] {
                    number(&status[group], entity)?;
                }
            }
        },
        "TC_457" | "TC_458" | "TC_2146" | "TC_2147" => demo_chunk(case, &admin, session)?,
        "TC_461" => {
            let response = admin.exercise(case, &[])?;
            for counter in ["accounts_created", "approvals_published", "responsibilities_created"] {
                positive(&response["data"], counter)?;
            }
            items(&response["data"], "notices")?;
            for target in SURFACES {
                let state = admin.get(target)?;
                let rows = if target.contains("procurement-responsibility") {
                    items(&state, "items")?
                } else {
                    state.as_array().ok_or("expected a foundation record list")?.as_slice()
                };
                if rows.is_empty() {
                    return Err(format!("foundation did not populate {target}").into());
                }
            }
        },
        "TC_462" => {
            let before_foundation = demo_foundation(session, &admin.token)
                .map_err(|error| format!("CSV_BLOCKED first foundation pass: {error}"))?;
            positive(&before_foundation["data"], "accounts_created")?;
            let before = snapshot(&admin)?;
            let accounts = before[0].as_array().ok_or("demo foundation did not return an account list")?;
            let user = accounts
                .iter()
                .find(|row| row["account"].as_str().is_some_and(|login| login != "admin"))
                .ok_or("demo foundation did not create a role account")?;
            let login = text(user, "account")?;
            let demo_password = "DemoFixturePassword!2929";
            admin.request(
                "PUT",
                &format!("/admin/admins/{}", text(user, "id")?),
                Some(&json!({"password":demo_password})),
                200,
            )?;
            session.login(login, demo_password)?;
            let stable = snapshot(&admin)?;
            let result = admin.exercise(case, &[])?;
            expect_field(&result["data"], "accounts_created", &json!(0))?;
            expect_field(&result["data"], "responsibilities_created", &json!(0))?;
            positive(&result["data"], "accounts_existing")?;
            positive(&result["data"], "responsibilities_existing")?;
            session.login(login, demo_password)?;
            unchanged(
                &stable,
                &snapshot(&admin)?,
                "foundation repeated account identities or responsibility rules",
            )?;
        },
        "TC_464" => {
            let marker = admin.post(
                "/admin/product-categories",
                &json!({"name":"演示清库计数夹具","product_kind":"PHYSICAL"}),
            )?;
            let count = session.demo_document_count()?;
            let response = admin.exercise(case, &[])?;
            let remaining = session.demo_document_count()?;
            let deleted = count
                .checked_sub(remaining)
                .filter(|count| *count > 0)
                .ok_or("demo reset did not delete any documents")?;
            expect_field(&response["data"], "deleted_documents", &json!(deleted))?;
            let retained = AdminClient::login(session)?;
            let list = retained.get("/admin/product-categories")?;
            if items(&list, "items")?.iter().any(|row| row["id"] == marker["id"]) {
                return Err("the disposable marker survived the demo reset".into());
            }
        },
        "TC_2149" => {
            let fixture = CommerceFixture::new(session)?;
            let (approver, _) = fixture.provision(
                "it-demo-different-approver",
                &[
                    "approval_instance:read",
                    "approval_instance:decide",
                    "sales_order:detail",
                    "work_item:list",
                    "work_item:detail",
                ],
            )?;
            fixture.publish_approval("sales_order", &approver)?;
            let before = admin.get(APPROVAL_VERSIONS)?;
            let response = admin.exercise(case, &[]);
            unchanged(
                &before,
                &admin.get(APPROVAL_VERSIONS)?,
                "the demo foundation changed a pre-existing published approval",
            )?;
            positive(&response?["data"], "approvals_mismatched")?;
        },
        "TC_466" | "TC_2151" | "TC_2152" => {
            let reader = admin.as_reader(if case.id == "TC_466" {
                "demo_master_data:remove"
            } else {
                "demo_master_data:read"
            })?;
            let before = snapshot(&admin)?;
            let response = reader.exercise(case, &[])?;
            failure(&response, "PERMISSION_DENIED")?;
            unchanged(&before, &snapshot(&admin)?, "an unauthorized demo request changed tracked records")?;
        },
        _ => return Err(format!("unhandled demo scenario {}", case.id).into()),
    }
    Ok(())
}

fn demo_foundation(session: &TestSession, token: &str) -> Result<Value> {
    let authorization = format!("Bearer {token}");
    let response = session.send_with_timeout(
        "POST",
        FOUNDATION,
        &[("Authorization", &authorization)],
        None,
        Duration::from_secs(90),
    )?;
    response.expect_status("POST", FOUNDATION, 200)?;
    let body = response.json()?;
    expect_field(&body, "success", &json!(true))?;
    Ok(body)
}

fn demo_chunk(case: &Case, admin: &AdminClient<'_>, session: &TestSession) -> Result<()> {
    let foundation = demo_foundation(session, &admin.token)
        .map_err(|error| format!("CSV_BLOCKED demo foundation prerequisite: {error}"))?;
    positive(&foundation["data"], "accounts_created")?;
    let first = match case.id.as_str() {
        "TC_458" | "TC_2146" => Some(admin.post(DEMO, &json!({}))?),
        _ => None,
    };
    let before = admin.get(DEMO)?;
    let report = &admin.exercise(case, &[])?["data"];
    let cursor = number(report, "next_cursor")?;
    let total = number(report, "total_steps")?;
    let created = number(report, "created")?;
    let restored = number(report, "restored")?;
    let skipped = number(report, "skipped")?;
    match case.id.as_str() {
        "TC_457" => {
            unchanged(&json!(8), &json!(cursor), "first demo page did not reach cursor eight")?;
            unchanged(
                &json!(cursor),
                &json!(created + restored + skipped),
                "first page applied an unexpected number of steps",
            )?;
        },
        "TC_458" => {
            let first = first.ok_or("missing demo first page")?;
            expect_field(&first, "next_cursor", &json!(8))?;
            if cursor <= 8 {
                return Err("continuation did not advance the demo cursor".into());
            }
        },
        "TC_2146" => {
            let first = first.ok_or("missing demo first page")?;
            expect_field(report, "created", &json!(0))?;
            expect_field(report, "restored", &json!(0))?;
            expect_field(report, "skipped", &first["next_cursor"])?;
            unchanged(&before, &admin.get(DEMO)?, "replaying demo generation changed record counts")?;
        },
        "TC_2147" => {
            expect_field(report, "done", &json!(true))?;
            expect_field(report, "next_cursor", &json!(total))?;
            if created + restored + skipped != 0 {
                return Err("a completed demo cursor applied steps".into());
            }
            unchanged(&before, &admin.get(DEMO)?, "cursor past end changed demo record counts")?;
        },
        _ => return Err("unknown demo generation case".into()),
    }
    expect_field(report, "done", &json!(cursor == total))
}

fn snapshot(admin: &AdminClient<'_>) -> Result<Vec<Value>> {
    SURFACES.iter().chain([&DEMO]).map(|path| admin.get(path)).collect()
}

fn notifications(case: &Case, session: &TestSession) -> Result<()> {
    if case.url == "/account/notifications/events" {
        return notification_events(case, session);
    }
    let admin = AdminClient::login(session)?;
    let owner_profile = admin.get("/account/profile")?;
    if case.id == "TC_2459" {
        let other = admin.as_reader("source_system:list")?;
        let peer_before = other.get(NOTIFICATIONS)?;
        expect_field(&admin.get(NOTIFICATIONS)?, "unread_count", &json!(0))?;
        session.seed_invalid_notification(text(&owner_profile, "userid")?).map_err(|error| {
            format!("CSV_BLOCKED isolated notification repository failure fixture: {error}")
        })?;
        let response = admin.exercise(case, &[])?;
        failure(&response, "INTERNAL_ERROR")?;
        expect_field(&response, "retryable", &json!(true))?;
        expect_field(&response, "data", &Value::Null)?;
        return unchanged(
            &peer_before,
            &other.get(NOTIFICATIONS)?,
            "another recipient's inbox changed during the scoped repository error",
        );
    }
    let count = match case.id.as_str() {
        "TC_677" => 22,
        "TC_2457" => 20,
        "TC_681" | "TC_683" => 2,
        _ => 3,
    };
    let own = session
        .seed_notifications(text(&owner_profile, "userid")?, count)
        .map_err(|error| format!("CSV_BLOCKED persisted notification prerequisite: {error}"))?;
    let other = if matches!(case.id.as_str(), "TC_676" | "TC_683" | "TC_2458") {
        let other = admin.as_reader("source_system:list")?;
        let profile = other.get("/account/profile")?;
        let other_id = session.seed_notifications(text(&profile, "userid")?, 1)?;
        Some((other, other_id))
    } else {
        None
    };
    match case.id.as_str() {
        "TC_676" | "TC_2457" => {
            let page = &admin.exercise(case, &[])?["data"];
            expect_field(page, "has_more", &json!(false))?;
            expect_field(page, "unread_count", &json!(count))?;
            let items = items(page, "items")?;
            check_order(items)?;
            unchanged(
                &actual_ids(items)?,
                &own.iter().map(String::as_str).collect(),
                "inbox returned the wrong recipient's notification IDs",
            )?;
        },
        "TC_677" => {
            let first = admin.get(NOTIFICATIONS)?;
            expect_field(&first, "has_more", &json!(true))?;
            let head = items(&first, "items")?;
            if head.len() != 20 {
                return Err("first notification page did not contain exactly 20 records".into());
            }
            let anchor = &head[19];
            let created_at = number(anchor, "created_at")?.to_string();
            let second = admin.exercise(
                case,
                &[("last_created_at", &created_at), ("last_notification_id", text(anchor, "id")?)],
            )?;
            expect_field(&second["data"], "has_more", &json!(false))?;
            let tail = items(&second["data"], "items")?;
            if tail.len() != own.len() - head.len() {
                return Err("notification continuation omitted or repeated rows".into());
            }
            expect_field(&tail[0], "created_at", &anchor["created_at"])?;
            let mut combined = head.to_vec();
            combined.extend_from_slice(tail);
            check_order(&combined)?;
            unchanged(
                &actual_ids(&combined)?,
                &own.iter().map(String::as_str).collect(),
                "notification cursor changed the recipient record set",
            )?;
        },
        "TC_680" | "TC_681" => {
            let id = &own[0];
            if case.id == "TC_681" {
                admin.request("POST", &format!("{NOTIFICATIONS}/{id}/read"), None, 200)?;
            }
            let before = admin.get(NOTIFICATIONS)?;
            let result = admin.exercise(case, &[("notification_id", id)])?;
            expect_field(&result, "data", &Value::Null)?;
            let after = admin.get(NOTIFICATIONS)?;
            let saved = inbox_item(&after, id)?;
            positive(saved, "read_at")?;
            let unread = number(&before, "unread_count")?;
            if case.id == "TC_681" {
                expect_field(&after, "unread_count", &json!(unread))?;
                expect_field(saved, "read_at", &inbox_item(&before, id)?["read_at"])?;
            } else {
                expect_field(inbox_item(&before, id)?, "read_at", &Value::Null)?;
                expect_field(&after, "unread_count", &json!(unread - 1))?;
            }
        },
        "TC_683" => {
            let (other, _) = other.ok_or("missing second notification recipient")?;
            let before = other.get(NOTIFICATIONS)?;
            expect_field(&before, "unread_count", &json!(1))?;
            let result = admin.exercise(case, &[])?;
            expect_field(&result["data"], "updated_count", &json!(2))?;
            expect_field(&admin.get(NOTIFICATIONS)?, "unread_count", &json!(0))?;
            unchanged(&before, &other.get(NOTIFICATIONS)?, "mark-all-read changed another inbox")?;
        },
        "TC_2458" => {
            let (other, others) = other.ok_or("missing second notification recipient")?;
            let id = &others[0];
            let result = admin.exercise(case, &[("another_recipient_notification_id", id)])?;
            failure(&result, "NOT_FOUND")?;
            expect_field(&result, "data", &Value::Null)?;
            expect_field(inbox_item(&other.get(NOTIFICATIONS)?, id)?, "read_at", &Value::Null)?;
        },
        _ => return Err("unknown persisted notification case".into()),
    }
    Ok(())
}

fn notification_events(case: &Case, session: &TestSession) -> Result<()> {
    session
        .enable_notification_feed()
        .map_err(|error| format!("CSV_BLOCKED live Mongo notification source: {error}"))?;
    let admin = AdminClient::login(session)?;
    let timeout = Duration::from_secs(if case.id == "TC_2462" { 70 } else { 25 });
    let other = matches!(case.id.as_str(), "TC_686" | "TC_2461")
        .then(|| admin.as_reader("source_system:list"))
        .transpose()?;
    let owner = if case.id == "TC_686" {
        other.as_ref().ok_or("missing test account for revocation")?
    } else {
        &admin
    };
    let profile = owner.get("/account/profile")?;
    let recipient = text(&profile, "userid")?;
    let started = Instant::now();
    let mut stream = session.open_notification_events(&owner.token, timeout)?;
    if stream.headers.get("content-type").and_then(|value| value.to_str().ok()) != Some("text/event-stream")
        || stream.headers.get("x-accel-buffering").and_then(|value| value.to_str().ok()) != Some("no")
    {
        return Err("the notification response did not advertise unbuffered event-stream delivery".into());
    }
    let initial = snapshot_frame(&mut stream)?;
    expect_field(&initial, "unread_count", &json!(0))?;
    match case.id.as_str() {
        "TC_685" => {
            session.seed_notifications(recipient, 2)?;
            expect_field(&snapshot_frame(&mut stream)?, "unread_count", &json!(2))?;
        },
        "TC_686" => {
            admin.request(
                "PUT",
                &format!("/admin/admins/{recipient}"),
                Some(&json!({"password":"ExpiredSessionChange!27"})),
                200,
            )?;
            owner.request("GET", "/account/profile", None, 401)?;
            session.seed_notifications(recipient, 1)?;
            check_stream_end(&mut stream, "auth")?;
        },
        "TC_2460" => {
            admin.post(
                "/account/data-transfers",
                &json!({"request_id":"it-notify-job-first","kind":"customers","input":{}}),
            )?;
            let event = next_frame(&mut stream)?;
            if event.event.as_deref() != Some("refresh") {
                return Err(format!("expected a job refresh event, got {event:?}").into());
            }
            let payload: Value = serde_json::from_str(&event.data)?;
            expect_field(&payload, "topics", &json!(["jobs"]))?;
            admin.post(
                "/account/data-transfers",
                &json!({"request_id":"it-notify-job-second","kind":"customers","input":{}}),
            )?;
            let next = next_frame(&mut stream)?;
            if next.event.as_deref() != Some("refresh") {
                return Err("connection did not deliver another job refresh".into());
            }
        },
        "TC_2461" => {
            let other = other.ok_or("missing second SSE recipient")?;
            let other_profile = other.get("/account/profile")?;
            let mut other_stream = session.open_notification_events(&other.token, timeout)?;
            expect_field(&snapshot_frame(&mut other_stream)?, "unread_count", &json!(0))?;
            session.seed_notifications(recipient, 2)?;
            expect_field(&snapshot_frame(&mut stream)?, "unread_count", &json!(2))?;
            session.seed_notifications(text(&other_profile, "userid")?, 3)?;
            expect_field(&snapshot_frame(&mut other_stream)?, "unread_count", &json!(3))?;
        },
        "TC_2462" => {
            let mut heartbeat = None;
            while let Some(event) = stream.next_event()? {
                if event.event.is_some() {
                    return Err(format!("idle notification stream sent {event:?}").into());
                }
                if event.comment.as_deref() == Some("heartbeat") && heartbeat.is_none() {
                    heartbeat = Some(started.elapsed());
                }
            }
            let first = heartbeat.ok_or("idle notification stream did not send a session heartbeat")?;
            if !(Duration::from_secs(14)..Duration::from_secs(24)).contains(&first) {
                return Err(
                    format!("expected first heartbeat after roughly 15 seconds, got {first:?}").into()
                );
            }
            let elapsed = started.elapsed();
            if !(Duration::from_secs(58)..Duration::from_secs(68)).contains(&elapsed) {
                return Err(
                    format!("idle stream closed after {elapsed:?}, expected roughly 60 seconds").into()
                );
            }
        },
        "TC_2463" => {
            session.disable_notification_feed()?;
            check_stream_end(&mut stream, "error")?;
        },
        _ => return Err("unknown live notification case".into()),
    }
    Ok(())
}

fn next_frame(stream: &mut NotificationStream) -> Result<NotificationEvent> {
    while let Some(frame) = stream.next_event()? {
        if frame.event.is_some() {
            return Ok(frame);
        }
    }
    Err("notification stream ended before the expected event".into())
}

fn snapshot_frame(stream: &mut NotificationStream) -> Result<Value> {
    let frame = next_frame(stream)?;
    if frame.event.as_deref() != Some("snapshot") {
        return Err(format!("expected a notification snapshot, got {frame:?}").into());
    }
    let body: Value = serde_json::from_str(&frame.data)?;
    if body.get("todo_count").is_none() {
        return Err("notification snapshot omitted todo_count".into());
    }
    items(&body, "topics")?;
    Ok(body)
}

fn check_stream_end(stream: &mut NotificationStream, expected: &str) -> Result<()> {
    let frame = next_frame(stream)?;
    if frame.event.as_deref() != Some(expected)
        || frame.data != "unavailable"
        || stream.next_event()?.is_some()
    {
        return Err(format!("expected {expected}=unavailable followed by EOF, got {frame:?}").into());
    }
    Ok(())
}

fn inbox_item<'a>(page: &'a Value, id: &str) -> Result<&'a Value> {
    items(page, "items")?
        .iter()
        .find(|row| row["id"] == id)
        .ok_or_else(|| format!("notification {id} is missing").into())
}

fn check_order(rows: &[Value]) -> Result<()> {
    for pair in rows.windows(2) {
        let first = (number(&pair[0], "created_at")?, text(&pair[0], "id")?);
        let second = (number(&pair[1], "created_at")?, text(&pair[1], "id")?);
        if first <= second {
            return Err("notifications are not strictly ordered by creation time and ID".into());
        }
    }
    Ok(())
}

fn actual_ids(rows: &[Value]) -> Result<HashSet<&str>> {
    rows.iter().map(|row| text(row, "id")).collect()
}

fn items<'a>(body: &'a Value, name: &str) -> Result<&'a [Value]> {
    body[name].as_array().map(Vec::as_slice).ok_or_else(|| format!("expected array {name} in {body}").into())
}

fn text<'a>(body: &'a Value, name: &str) -> Result<&'a str> {
    body[name]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("expected text {name} in {body}").into())
}

fn number(body: &Value, name: &str) -> Result<u64> {
    body[name].as_u64().ok_or_else(|| format!("expected numeric {name} in {body}").into())
}

fn positive(body: &Value, name: &str) -> Result<()> {
    if number(body, name)? > 0 {
        return Ok(());
    }
    Err(format!("expected positive {name} in {body}").into())
}

fn unchanged<T: PartialEq>(before: &T, after: &T, description: &str) -> Result<()> {
    if before == after { Ok(()) } else { Err(description.to_owned().into()) }
}

const DEMO_CASES: &[(&str, &str)] = &[
    ("TC_455", "success=true，演示开关开启，data.enabled=true，返回 planned、active、removed 各类计数"),
    (
        "TC_457",
        "success=true，在启用演示功能的隔离库运行，data 返回 next_cursor、total_steps、done 和本批统计",
    ),
    ("TC_458", "success=true，前置首批返回 next_cursor=8，data 返回后续批次统计，游标继续推进或 done=true"),
    ("TC_461", "success=true，演示开关开启且具备权限，返回岗位账号、审批流程及责任规则的准备报告"),
    ("TC_462", "success=true，前置已执行补齐，已有账号身份及密码保留，已有默认责任规则不重复创建"),
    (
        "TC_464",
        "success=true，仅在启用演示开关的独立一次性数据库中执行，data.deleted_documents 等于删除文档数，原 admin 仍可登录",
    ),
    (
        "TC_466",
        "success=false，code=PERMISSION_DENIED，使用独立临时数据库，令牌属于非内建超管，现有文档计数保持不变",
    ),
    (
        "TC_2146",
        "success=true，前置已完整应用首批且依赖仍正常，data.created=0、restored=0、skipped 等于首批计划数，业务记录不重复",
    ),
    (
        "TC_2147",
        "success=true，仅在启用演示功能和有效基础配置的隔离库验证，next_cursor=total_steps，done=true，created、restored 和 skipped 均为 0",
    ),
    (
        "TC_2149",
        "success=true，在演示隔离库中预置已发布但偏离规格的流程，approvals_mismatched 增加，预置流程的发布版本未被改变",
    ),
    (
        "TC_2151",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 demo_master_data:apply，在启用演示的隔离库中断言未生成数据",
    ),
    (
        "TC_2152",
        "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 demo_master_data:apply，在启用演示的隔离库中断言未写入岗位、审批或责任规则",
    ),
];

const NOTIFICATION_CASES: &[(&str, &str)] = &[
    (
        "TC_676",
        "预置本人和另一账号各有消息，data.items 仅含本人消息，按 created_at、id 降序，最多 20 条。unread_count 为本人全部未读数",
    ),
    (
        "TC_677",
        "预置 21 条以上本人消息且页边界有同秒记录，以首页末条构造游标，两页无重复且同秒后续记录仍可读取",
    ),
    ("TC_680", "success=true，data=null。查询收件箱验证该记录 read_at 非空且未读数减一"),
    ("TC_681", "预置该条本人消息已读，success=true。read_at 与未读总数保持不变"),
    (
        "TC_683",
        "预置本人 2 条未读、其他账号有未读，data.updated_count=2。本人未读清零，另一账号未读数保持原值",
    ),
    (
        "TC_685",
        "配置可用通知事件源，Content-Type=text/event-stream，X-Accel-Buffering=no。首帧 event=snapshot，data 含 unread_count、todo_count、topics。本人未读发生变化后收到新快照",
    ),
    (
        "TC_686",
        "先收到 snapshot，随后令原会话失效。在变更或心跳复验时收到 event=auth 且 data=unavailable，事件流关闭",
    ),
    (
        "TC_2457",
        "预置当前账号恰好 20 条未删除消息。data.items 长度为 20，has_more=false，unread_count 为本人未读总数",
    ),
    (
        "TC_2458",
        "使用另一有效账号发起。success=false，code=NOT_FOUND，data=null，原收件人随后查询的 read_at 仍为空",
    ),
    ("TC_2459", "通知仓储替身报告读取失败。success=false，code=INTERNAL_ERROR，retryable=true，data=null"),
    (
        "TC_2460",
        "首帧后仅发布当前测试账号可接收的 jobs 变化。后续 event=refresh，data.topics 包含 jobs，客户端继续保持连接",
    ),
    (
        "TC_2461",
        "订阅两个不同账号，单独为其中一位发布收件箱变化。仅该账号收到对应 snapshot，其 unread_count 更新",
    ),
    (
        "TC_2462",
        "使用可控时钟和有效会话，首帧后不发布业务变化。15 秒会话复验通过后收到 heartbeat 注释，约 60 秒时流结束",
    ),
    (
        "TC_2463",
        "有效 JWT 已通过中间件，通知事件源从可用变为不可用。下一次复验发送 event=error 和 data=unavailable 后关闭",
    ),
];
