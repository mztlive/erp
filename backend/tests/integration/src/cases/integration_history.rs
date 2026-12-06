//! API contracts for immutable reconciliation history without a formal work item.

use serde_json::json;

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::commerce::{array, fixtures::SalesFixture, text};
use super::fulfillment::supplier_direct::DirectShipment;
use super::operations_input::{check_message, data, exercise, failure};
use super::supplier::{IntegrationRecovery, integration_recovery};
use super::supplier_returns::independent_supplier_refund;

const DIFFERENCES: &str = "/admin/integration/differences";
const WORK_ITEMS: &str = "/admin/work-items?scope=mine&page=1&page_size=100";
const RUN: &str = "w29-historical-difference";

pub(super) fn cases() -> Vec<RegisteredCase> {
    let mut cases: Vec<_> = [
        ("TC_621", "success=true，预置没有关联工作项且决定序号为 0 的差异及可核验关联证据，返回 resolution_record_id，is_terminal=false"),
        ("TC_2330", "success=false，code=CONFLICT，前置完全相同的差异事实已登记，差异、任务和审计均不增加"),
        ("TC_2333", "success=false，code=CONFLICT，前置无关联正式任务但最新决定序号大于 0，请求预期序号为 0，未追加记录"),
        ("TC_2334", "success=true，预置无关联正式任务、决定序号 0，选择有效原因，提交业务对象核验证据及由不同人员提供的独立复核证据，data.resulting_status=CONFIRMED_NO_ERROR、is_terminal=true"),
        ("TC_2336", "success=false，code=CONFLICT，前置无关联正式任务且序号 1 已形成终态，禁止继续追加决定"),
        ("TC_2351", "success=false，code=BUSINESS_RULE_BLOCKED，无工作项、版本及原因正确但证据集合只有业务对象核验，未追加终态决定"),
        ("TC_2352", "success=false，code=CONFLICT，当前原因注册表版本为 1，原因及证据条件匹配，提示刷新审核数据"),
    ]
    .into_iter()
    .map(|(id, expected_contract)| RegisteredCase {
        module: "integration_ops",
        id,
        expected_contract,
        handler: CaseHandler::Scenario(if id == "TC_2330" { duplicate } else { decide }),
    })
    .collect();
    cases.push(RegisteredCase {
        module: "work_item",
        id: "TC_3397",
        expected_contract: "前置为目标账号满足该采购单的全部开放履约事项资格，转交返回新版本，采购责任人及所有关联开放履约任务转给该人，已结束历史任务的负责人保持原值",
        handler: CaseHandler::Scenario(reassign_purchase),
    });
    cases
}

fn duplicate(case: &Case, session: &TestSession) -> Result<()> {
    let sales = SalesFixture::new(session)?;
    let sale = sales.create_effective("IT-W29-DUPLICATE", 1)?;
    let sale_id = text(&sale, "id")?;
    let base = &sales.base;
    let token = &base.token;
    let reference = format!("it:reconcile:{RUN}");
    let history = session.seed_integration_history(json!({"scenario":"duplicate",
        "business_object_id":sale_id,"owner_user_id":base.account,"owner_org_unit_id":base.org_id,
        "left_fact_reference":reference,"right_fact_reference":null}))?;
    let id = text(&history, "id")?;
    let path = format!("{DIFFERENCES}/{id}");
    let detail = data(session, token, &path)?;
    expect_field(&detail, "business_object_id", &json!(sale_id))?;
    expect_field(&detail, "business_object_type", &json!("sales_order"))?;
    expect_field(&detail, "difference_type", &json!("amount"))?;
    expect_field(&detail, "owner_user_id", &json!(base.account))?;
    expect_field(&detail, "left_fact_reference", &json!(reference))?;
    let differences = format!("{DIFFERENCES}?business_object_id={sale_id}&page_size=100");
    let audit = "/admin/audit-logs?resource_type=reconciliation_difference&success=true&page_size=100";
    let ledger = || -> Result<_> {
        let differences = data(session, token, &differences)?;
        let work = data(session, token, WORK_ITEMS)?;
        let audit = data(session, token, audit)?;
        Ok((differences["items"].clone(), work["items"].clone(), audit["items"].clone()))
    };
    let before = ledger()?;
    let response = exercise(
        case,
        session,
        token,
        &[("run_id", RUN), ("sales_order_id", sale_id), ("integration_owner_id", &base.account)],
    );
    if before != ledger()? || detail != data(session, token, &path)? {
        return Err("duplicate reconciliation registration changed differences, work items or audits".into());
    }
    failure(&response?, "CONFLICT")
}

fn decide(case: &Case, session: &TestSession) -> Result<()> {
    let IntegrationRecovery { admin, owner, org, connection, evidence, .. } =
        integration_recovery(session)
            .map_err(|error| format!("CSV_BLOCKED authentic supplier connection recovery: {error}"))?;
    let (org, review) = if matches!(case.id.as_str(), "TC_2334" | "TC_2352") {
        let sales = SalesFixture::new(session)?;
        let sale = sales.create_effective("IT-W29-INDEPENDENT-REVIEW", 1)?;
        let evidence = independent_supplier_refund(&sales, &sale)
            .map_err(|error| format!("CSV_BLOCKED independent approved financial evidence: {error}"))?;
        (sales.base.org_id, Some(evidence))
    } else {
        (org, None)
    };
    let (scenario, version) = match case.id.as_str() {
        "TC_2333" => ("evidence", 1),
        "TC_2336" => ("terminal", 1),
        _ => ("open", 0),
    };
    let history = session.seed_integration_history(json!({"scenario":scenario,
        "business_object_id":connection,"owner_user_id":owner,"owner_org_unit_id":org,
        "left_fact_reference":evidence,"right_fact_reference":review}))?;
    let id = text(&history, "id")?;
    let path = format!("{DIFFERENCES}/{id}");
    let before = data(session, &admin, &path)?;
    expect_field(&before, "business_object_id", &json!(connection))?;
    expect_field(&before, "version", &json!(version))?;
    expect_field(&before, "left_fact_reference", &json!(evidence))?;
    expect_field(&before, "right_fact_reference", &json!(review))?;
    expect_field(&before, "owner_user_id", &json!(owner))?;
    let records = array(&before, "resolutions")?;
    if records.len() != version {
        return Err(format!("expected {version} historical decisions, got {}", records.len()).into());
    }
    if version == 1 {
        expect_field(&records[0], "resolution_no", &json!(1))?;
        let action = if scenario == "terminal" { "confirm_no_error" } else { "add_evidence" };
        expect_field(&records[0], "resolution_action", &json!(action))?;
    }
    assert_no_task(session, &admin, id)?;
    let registry = &before["reconciliation_reason_registry"];
    let registry_id = if version == 0 {
        expect_field(registry, "reason_registry_version", &json!(1))?;
        let reason = array(registry, "registered_reasons")?
            .iter()
            .find(|reason| reason["registered_reason_id"] == "BUSINESS_CONFIRMED_NO_ERROR")
            .ok_or("the current direct reconciliation reason is missing from its registry")?;
        expect_field(reason, "conclusion", &json!("CONFIRM_NO_ERROR"))?;
        text(registry, "reason_registry_id")?
    } else {
        "w29-reconciliation-reasons"
    };
    let response = exercise(
        case,
        session,
        &admin,
        &[
            ("difference_id", id),
            ("run_id", RUN),
            ("verified_evidence_record_id", &evidence),
            ("reason_registry_id", registry_id),
            ("registered_reason_id", "BUSINESS_CONFIRMED_NO_ERROR"),
            ("verified_distinct_review_id", review.as_deref().unwrap_or_default()),
        ],
    );
    let after = data(session, &admin, &path)?;
    assert_no_task(session, &admin, id)?;
    if case.expected_status >= 400 || response.is_err() {
        expect_field(&after, "version", &before["version"])?;
        expect_field(&after, "resolutions", &before["resolutions"])?;
        let response = response?;
        if case.id == "TC_2351" {
            failure(&response, "BUSINESS_RULE_BLOCKED")?;
            return check_message(&response, "终态证据尚未满足固定策略要求");
        }
        failure(&response, "CONFLICT")?;
        if case.id == "TC_2352" {
            check_message(&response, "对账原因注册表已变化，请刷新后重试")?;
        }
        return Ok(());
    }
    let response = response?;
    expect_field(&response, "success", &json!(true))?;
    let result = &response["data"];
    let terminal = case.id == "TC_2334";
    expect_field(result, "is_terminal", &json!(terminal))?;
    if terminal {
        expect_field(result, "resulting_status", &json!("CONFIRMED_NO_ERROR"))?;
    }
    expect_field(&after, "version", &json!(1))?;
    let [record] = array(&after, "resolutions")? else {
        return Err("the direct reconciliation command did not append exactly one decision".into());
    };
    expect_field(record, "id", &json!(text(result, "resolution_record_id")?))
}

fn assert_no_task(session: &TestSession, token: &str, id: &str) -> Result<()> {
    let work = data(session, token, WORK_ITEMS)?;
    if array(&work, "items")?.iter().any(|item| item["business_object_id"] == id) {
        return Err("legacy reconciliation difference unexpectedly has a formal work item".into());
    }
    Ok(())
}

fn reassign_purchase(case: &Case, session: &TestSession) -> Result<()> {
    let shipment = DirectShipment::new(session, false)
        .map_err(|error| format!("CSV_BLOCKED approved supplier-direct purchase: {error}"))?;
    let base = &shipment.sales.base;
    let purchase_path = format!("/admin/purchase-orders/{}", shipment.purchase);
    let purchase = data(session, &base.token, &purchase_path)?;
    let owner = text(&purchase, "owner_user_id")?;
    let work = data(session, &base.token, WORK_ITEMS)?;
    let original = array(&work, "items")?
        .iter()
        .find(|row| row["business_object_id"] == shipment.delivery && row["status"] == "OPEN")
        .ok_or("approved direct delivery did not produce a live work item")?;
    let id = text(original, "id")?;
    let history = session
        .seed_purchase_fulfillment_history(json!({"delivery_id":shipment.delivery,"work_item_id":id}))?;
    let sibling = text(&history, "open_id")?;
    let historical = text(&history, "closed_id")?;
    let (target, _) = base.provision(
        "it-po-reassignment",
        &[
            "work_item:list",
            "work_item:detail",
            "purchase_order:detail",
            "sales_order:detail",
            "delivery:list",
            "delivery:detail",
            "delivery:update",
            "delivery:post",
        ],
    )?;
    base.request(
        "POST",
        "/admin/resource-grants",
        Some(&json!({
            "command_id":"it-grant-purchase-reassignment-sale", "recipient":target,
            "targets":[{"resource":"sales_order","id":shipment.sale_id}],
            "reason":"配置履约任务实际销售来源的独立读取权",
        })),
    )?;
    let read = |id: &str| data(session, &base.token, &format!("/admin/work-items/{id}"));
    let before = read(id)?;
    let other_before = read(sibling)?;
    let closed_before = read(historical)?;
    for item in [&before, &other_before, &closed_before] {
        expect_field(item, "owner_user_id", &json!(owner))?;
    }
    expect_field(&before, "status", &json!("OPEN"))?;
    expect_field(&other_before, "status", &json!("OPEN"))?;
    expect_field(&closed_before, "status", &json!("CLOSED"))?;
    for id in [id, sibling] {
        let candidates = data(session, &base.token, &format!("/admin/work-items/{id}/reassign-candidates"))?;
        if !candidates
            .as_array()
            .ok_or("reassignment candidates must be an array")?
            .iter()
            .any(|candidate| candidate["user_id"] == target)
        {
            return Err(format!("CSV_BLOCKED target is absent from the eligible candidates for {id}").into());
        }
    }
    let response = exercise(
        case,
        session,
        &base.token,
        &[
            ("work_item_id", id),
            ("task_version", text(&before, "task_version")?),
            ("new_owner_user_id", &target),
            ("request_key", "it-purchase-fulfillment-reassign"),
        ],
    )?;
    expect_field(&response, "success", &json!(true))?;
    expect_field(&response["data"], "id", &json!(id))?;
    let after = read(id)?;
    expect_field(&response["data"], "task_version", &after["task_version"])?;
    for (original, updated) in [(&before, after), (&other_before, read(sibling)?)] {
        expect_field(&updated, "owner_user_id", &json!(target))?;
        expect_field(&updated, "status", &json!("OPEN"))?;
        if text(&updated, "task_version")?.parse::<u64>()?
            <= text(original, "task_version")?.parse::<u64>()?
        {
            return Err("reassignment did not advance the open fulfillment task's version".into());
        }
    }
    expect_field(&data(session, &base.token, &purchase_path)?, "owner_user_id", &json!(target))?;
    let closed = read(historical)?;
    for field in ["status", "owner_user_id", "task_version"] {
        expect_field(&closed, field, &closed_before[field])?;
    }
    Ok(())
}
