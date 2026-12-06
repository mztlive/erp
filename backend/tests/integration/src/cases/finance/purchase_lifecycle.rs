//! Draft edits and procurement changes on an authentic warehouse purchase.

use serde_json::{Value, json};

use crate::cases::commerce::fixtures::SalesFixture;
use crate::cases::commerce::reviews::{approve_quantity_change, configure as sales_change_approver};
use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{RegisteredCase, bind_template, expect_field};

use super::physical_purchase::PhysicalSourcing;
use super::purchase_fixtures::{PendingPurchase, open_approval_task};
use super::{
    array, assign_home_department, data, doc_request, expected_error, nonempty, provision_account,
    publish_single_node_approval, scenario,
};

const CHANGES: &str = "/admin/purchase-change-orders";
const CHANGE_KEY: &str = "erp-it-start-procurement-change";

pub(super) fn cases() -> Vec<RegisteredCase> {
    CONTRACTS.iter().map(|&(id, contract)| scenario("purchase_order", id, contract, run)).collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(case.id.as_str(), "TC_810" | "TC_2657") {
        return source_maintenance(case, session);
    }
    let sales = SalesFixture::new(session).map_err(|error| format!("CSV_BLOCKED sale fixture: {error}"))?;
    let quantity = if case.id == "TC_804" { 2 } else { 1 };
    let sale = sales
        .create_effective("ERP-IT-PURCHASE-LIFECYCLE", quantity)
        .map_err(|error| format!("CSV_BLOCKED effective sale fixture: {error}"))?;
    let source = PhysicalSourcing::for_sale(&sales, &sale)
        .map_err(|error| format!("CSV_BLOCKED sourcing fixture: {error}"))?;
    let purchase = source
        .pending_with_quantity("erp-it-purchase-lifecycle", quantity)
        .map_err(|error| format!("CSV_BLOCKED warehouse purchase fixture: {error}"))?;
    if matches!(case.id.as_str(), "TC_804" | "TC_806" | "TC_808") {
        return purchase_draft(case, &purchase);
    }
    purchase.approve(&purchase.decision("erp-it-purchase-lifecycle-approve")?)?;
    let approved = purchase.verify_approved("106.00")?;
    purchase_change(case, &purchase, &approved.order)
}

fn source_maintenance(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let sale = sales.create_effective("ERP-IT-PURCHASE-SOURCE-UPDATE", 3)?;
    let source = PhysicalSourcing::for_sale(&sales, &sale)?;
    let purchase = source.pending_with_quantity("it-purchase-source-update-original", 3)?;
    purchase.approve(&purchase.decision("it-purchase-source-update-approval")?)?;
    purchase.verify_approved("318.00")?;
    let original = sales.order(&source.sales_id)?;
    let reviewer = sales_change_approver(&sales)?;
    let revised =
        approve_quantity_change(&sales, &original, &reviewer, "2", "it-purchase-source-update-two")?;
    let initial = purchase.recent_order()?;
    let initial_update = &initial["source_update"];
    let record_id = nonempty(initial_update, "record_id")?;
    expect_field(initial_update, "affected", &json!(true))?;
    expect_field(initial_update, "record_version", &json!(1))?;
    let retry = case.id == "TC_2657";
    if retry {
        approve_quantity_change(&sales, &revised, &reviewer, "1", "it-purchase-source-update-one")?;
    }
    let order = purchase.recent_order()?;
    let before = &order["source_update"];
    expect_field(before, "record_id", &json!(record_id))?;
    expect_field(before, "record_version", &json!(if retry { 2 } else { 1 }))?;
    let task_queue = data(
        session,
        purchase.admin,
        "GET",
        &format!(
            "/admin/work-items?scope=mine&work_item_type=PURCHASE_SOURCE_UPDATE&sales_order_ids={}",
            source.sales_id
        ),
        None,
    )?;
    let [task] = array(&task_queue["items"], "open purchase source update tasks")? else {
        return Err(format!("expected one open purchase source update task: {task_queue}").into());
    };
    expect_field(task, "business_object_id", &json!(purchase.purchase_id))?;
    expect_field(task, "status", &json!("OPEN"))?;
    let response =
        doc_request(session, case, purchase.admin, &[("purchase_order_id", &purchase.purchase_id)])?;
    let after = purchase.recent_order()?;
    let task_path = format!("/admin/work-items/{}", nonempty(task, "id")?);
    let task_after = data(session, purchase.admin, "GET", &task_path, None)?;
    if retry {
        expected_error(&response, "CONFLICT")?;
        expect_field(&after, "source_update", before)?;
        expect_field(&task_after, "status", &json!("OPEN"))?;
        return expect_field(&task_after, "task_version", &task["task_version"]);
    }
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response, "data", &Value::Null)?;
    expect_field(&after["source_update"], "affected", &json!(false))?;
    expect_field(&after["source_update"], "last_resolution", &json!("MAINTAINED"))?;
    expect_field(&after["source_update"], "last_maintain_note", &json!("供货确认后维持原采购"))?;
    expect_field(&task_after, "status", &json!("COMPLETED"))
}

fn purchase_draft(case: &Case, purchase: &PendingPurchase<'_>) -> Result<()> {
    let (session, admin) = (purchase.session, purchase.admin);
    let order_path = format!("/admin/purchase-orders/{}", purchase.purchase_id);
    let pending = purchase.recent_order()?;
    data(
        session,
        admin,
        "POST",
        &format!("{order_path}/cancel-approval"),
        Some(&json!({
            "expected_lock_version":pending["version"],"reason":"需修订采购资料","idempotency_key":"erp-it-procurement-draft-recover",
        })),
    )?;
    let before = purchase.recent_order()?;
    expect_field(&before, "status", &json!("DRAFT"))?;
    let first_line = &before["lines"][0];
    let line_id = nonempty(first_line, "line_id")?;
    if case.id == "TC_804" {
        expect_field(first_line, "quantity", &json!("2"))?;
    }
    let vars = [
        ("purchase_order_id", purchase.purchase_id.as_str()),
        ("purchase_draft_line_id", line_id.as_str()),
        ("idempotency_key", "erp-it-purchase-draft-command"),
    ];
    let mut command: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    command["expected_lock_version"] = before["version"].clone();
    let response = session.request(
        &case.method,
        &bind_template(&case.url, &vars)?,
        Some(admin),
        Some(&command),
        case.expected_status,
    )?;
    expect_field(&response, "success", &json!(true))?;
    let after = purchase.recent_order()?;
    expect_field(&after, "id", &json!(purchase.purchase_id))?;
    match case.id.as_str() {
        "TC_804" => {
            expect_field(&after, "status", &json!("DRAFT"))?;
            expect_field(&response["data"], "lock_version", &after["version"])?;
            expect_field(&after["lines"][0], "quantity", &json!("1"))
        },
        "TC_806" => {
            expect_field(&after, "status", &json!("VOIDED"))?;
            expect_field(&purchase.payable_page()?, "total", &json!(0))
        },
        "TC_808" => {
            expect_field(&after, "status", &json!("IN_APPROVAL"))?;
            let task = purchase.recent_task()?;
            expect_field(&task, "business_object_id", &json!(purchase.purchase_id))?;
            let after_id = nonempty(&after, "current_submission_id")?;
            if after_id == purchase.submission_id {
                return Err("resubmission did not create a new immutable submission".into());
            }
            expect_field(&response["data"], "submission_id", &json!(after_id))
        },
        _ => Err("unknown purchase draft scenario".into()),
    }
}

fn purchase_change(case: &Case, purchase: &PendingPurchase<'_>, order: &Value) -> Result<()> {
    let (session, admin) = (purchase.session, purchase.admin);
    let purchase_id = purchase.purchase_id.as_str();
    let old_revision = nonempty(order, "current_revision_id")?;
    let approver_name = "finance-purchase-change-review";
    let approver_id = provision_account(
        session,
        admin,
        approver_name,
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "work_item:detail",
            "work_item:list",
            "purchase_order:detail",
            "purchase_change_order:detail",
        ],
    )?;
    assign_home_department(session, admin, &approver_id)?;
    publish_single_node_approval(session, admin, "purchase_change_order", &approver_id)?;
    let root = format!("/admin/purchase-orders/{purchase_id}/changes");
    let command = json!({
        "expected_lock_version":order["version"],"reason":"调整采购资料","idempotency_key":CHANGE_KEY,
    });
    let created = if case.id == "TC_815" {
        let vars = [("purchase_order_id", purchase_id), ("idempotency_key", CHANGE_KEY)];
        let path = bind_template(&case.url, &vars)?;
        let response =
            session.request(&case.method, &path, Some(admin), Some(&command), case.expected_status)?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(session, admin, "POST", &root, Some(&command))?
    };
    let change = nonempty(&created, "change_id")?;
    expect_field(&created, "base_revision_id", &json!(old_revision))?;
    let path = format!("{CHANGES}/{change}");
    let snapshot = data(session, admin, "GET", &path, None)?;
    expect_field(&snapshot, "purchase_order_id", &json!(purchase_id))?;
    expect_field(&snapshot, "base_revision_id", &json!(old_revision))?;
    expect_field(&snapshot, "status", &json!("DRAFT"))?;
    let vars = [
        ("purchase_order_id", purchase_id),
        ("purchase_change_id", change.as_str()),
        ("idempotency_key", CHANGE_KEY),
    ];
    let draft_path = format!("{path}/draft");
    match case.id.as_str() {
        "TC_815" => Ok(()),
        "TC_817" | "TC_2658" => {
            let replay = if case.id == "TC_2658" {
                data(session, admin, "POST", &root, Some(&command)).and_then(|replay| {
                    expect_field(&replay, "change_id", &json!(change))?;
                    expect_field(&replay, "base_revision_id", &json!(old_revision))
                })
            } else {
                Ok(())
            };
            let page = if case.id == "TC_817" {
                let response = doc_request(session, case, admin, &vars)?;
                expect_field(&response, "success", &json!(true))?;
                response["data"].clone()
            } else {
                data(session, admin, "GET", &format!("{CHANGES}?purchase_order_id={purchase_id}"), None)?
            };
            expect_field(&page, "total", &json!(1))?;
            let [row] = array(&page["items"], "linked purchase changes")? else {
                return Err(format!("expected a single purchase change: {page}").into());
            };
            expect_field(row, "id", &json!(change))?;
            expect_field(row, "purchase_order_id", &json!(purchase_id))?;
            replay.map_err(|error| {
                format!("{error}; independent readback still has exactly the original draft {change}").into()
            })
        },
        "TC_819" => {
            let response = doc_request(session, case, admin, &vars)?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(change))?;
            expect_field(&response["data"], "base_revision_id", &json!(old_revision))?;
            expect_field(&response["data"], "purchase_order_id", &json!(purchase_id))
        },
        "TC_827" => {
            let response = session.request(
                "POST",
                &bind_template(&case.url, &vars)?,
                Some(admin),
                Some(&json!({
                    "expected_lock_version":snapshot["version"],
                })),
                case.expected_status,
            )?;
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "id", &json!(change))?;
            expect_field(&data(session, admin, "GET", &path, None)?, "status", &json!("VOIDED"))?;
            expect_field(&purchase.recent_order()?, "current_revision_id", &json!(old_revision))
        },
        "TC_826" | "TC_824" | "TC_820" | "TC_822" => {
            edit_change(case, purchase, order, &change, &snapshot, &draft_path)
        },
        _ => Err("unknown purchase change scenario".into()),
    }
}

fn edit_change(
    case: &Case,
    purchase: &PendingPurchase<'_>,
    order: &Value,
    id: &str,
    snapshot: &Value,
    draft_path: &str,
) -> Result<()> {
    let (session, admin) = (purchase.session, purchase.admin);
    let draft = if case.id == "TC_826" {
        let response = doc_request(session, case, admin, &[("purchase_change_id", id)])?;
        expect_field(&response, "success", &json!(true))?;
        response["data"].clone()
    } else {
        data(session, admin, "GET", draft_path, None)?
    };
    let [line] = array(&draft["lines"], "draft target lines")? else {
        return Err(format!("expected a single change draft line: {draft}").into());
    };
    expect_field(&draft, "version", &snapshot["version"])?;
    expect_field(line, "sales_order_line_id", &order["lines"][0]["sales_order_line_id"])?;
    if case.id == "TC_826" {
        return expect_field(line, "quantity", &order["lines"][0]["quantity"]);
    }
    let mut target = line.clone();
    target["specification"] = json!("更新目标规格");
    let edited = data(
        session,
        admin,
        "POST",
        draft_path,
        Some(&json!({
            "expected_lock_version":draft["version"],"lines":[target],"payment_term_code":draft["payment_term_code"],
            "reason":"更新目标明细","idempotency_key":"erp-it-save-purchase-change",
        })),
    )?;
    expect_field(&edited["lines"][0], "specification", &json!("更新目标规格"))?;
    if case.id == "TC_824" {
        let stored = data(session, admin, "GET", draft_path, None)?;
        expect_field(&stored, "version", &edited["version"])?;
        return expect_field(&stored, "lines", &edited["lines"]);
    }
    let approver = session.login("finance-purchase-change-review", session.admin_password())?;
    let submit_path = format!("{CHANGES}/{id}/submit");
    let submitted = data(
        session,
        admin,
        "POST",
        &submit_path,
        Some(&json!({
            "expected_lock_version":edited["version"],"lines":edited["lines"],"payment_term_code":edited["payment_term_code"],
            "idempotency_key":"erp-it-submit-purchase-change",
        })),
    )?;
    expect_field(&submitted, "id", &json!(id))?;
    expect_field(&submitted, "status", &json!("IN_APPROVAL"))?;
    let task = open_approval_task(session, &approver, "purchase_change_order", id)?;
    if case.id == "TC_820" {
        return expect_field(&task, "business_object_id", &json!(id));
    }
    let vars = [("purchase_change_id", id), ("idempotency_key", "erp-it-withdraw-purchase-change")];
    let response = session.request("POST",&bind_template(&case.url,&vars)?,Some(admin),Some(&json!({
        "expected_lock_version":submitted["version"],"reason":"需修订变更内容","idempotency_key":"erp-it-withdraw-purchase-change",
    })),case.expected_status)?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response, "data", &Value::Null)?;
    let refreshed =
        data(session, admin, "GET", &format!("/admin/work-items/{}", nonempty(&task, "id")?), None)?;
    expect_field(&refreshed, "status", &json!("CLOSED"))?;
    expect_field(&data(session, admin, "GET", &format!("{CHANGES}/{id}"), None)?, "status", &json!("DRAFT"))
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_810",
        "success=true，以存在待处理来源更新的采购单执行，data=null，回查该条更新已被处理。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_2657",
        "来源更新记录当前版本为 2，当前账号有处理资格。success=false，code=CONFLICT，提示采购依据已更新，原待处理项保留",
    ),
    (
        "TC_804",
        "success=true，以可编辑采购草稿和当前版本执行，data 返回保存结果，刷新详情可见更新后的数量。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_806",
        "success=true，以具备作废资格的未执行采购单执行，data 返回作废结果，详情状态为 VOIDED。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_808",
        "success=true，以完整采购草稿及当前版本执行，data 返回提交结果，审批记录与同一采购单关联。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_815",
        "success=true，以具备变更资格的生效采购单执行，data.change_id 非空，可回查变更草稿。数值版本取对应测试数据的当前值",
    ),
    ("TC_817", "success=true，data 返回与该采购单关联的变更分页结果"),
    ("TC_819", "success=true，data 返回指定变更单、目标版本及关联原采购单"),
    (
        "TC_820",
        "success=true，以当前草稿版本和有效目标行执行，data 返回同一变更单及提交后的状态。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_822",
        "success=true，以有撤回资格的待审变更单执行，data=null，回查审批已撤回。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_824",
        "success=true，以可编辑变更草稿执行，data 返回最新目标行和版本。数值版本取对应测试数据的当前值",
    ),
    ("TC_826", "success=true，data 返回可编辑变更草稿及其当前锁版本和目标行"),
    (
        "TC_827",
        "success=true，以可作废的变更草稿执行，data 返回原变更单，回查其作废状态。数值版本取对应测试数据的当前值",
    ),
    (
        "TC_2658",
        "以同一当前采购责任人及同一请求首次发起变更后重试。data.change_id 与首次一致，仅一张待编辑变更单",
    ),
];
