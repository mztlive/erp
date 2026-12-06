//! Inventory ledger, adjustment, optimistic concurrency and approval workflows.

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, expect_field};

use super::finance::{provision_account, publish_single_node_approval};
use super::operations_input::{check_message, data, exercise, failure};
use super::warehouse::WarehouseApi;

const ADJUSTMENTS: &str = "/admin/stock-adjustments";
const MOVEMENTS: &str = "/admin/stock-movements";
const ADJUSTMENT_NO: &str = "IT-STOCK-ADJUST";

pub fn cases() -> Vec<RegisteredCase> {
    CONTRACTS
        .iter()
        .map(|&(id, expected_contract)| RegisteredCase {
            module: "inventory",
            id,
            expected_contract,
            handler: CaseHandler::Scenario(run),
        })
        .collect()
}

fn run(case: &Case, session: &TestSession) -> Result<()> {
    let stock = Stock::new(session).map_err(|e| format!("CSV_BLOCKED inventory fixture setup: {e}"))?;
    match case.id.as_str() {
        "TC_623" | "TC_624" | "TC_625" | "TC_626" | "TC_628" | "TC_2367" | "TC_2368" | "TC_2369" => {
            ledger(case, &stock)
        },
        "TC_632" | "TC_634" | "TC_637" | "TC_638" | "TC_640" | "TC_641" | "TC_2372" | "TC_2373"
        | "TC_2374" | "TC_2375" | "TC_2376" | "TC_2378" => draft_case(case, &stock),
        _ => approval_case(case, &stock),
    }
}

fn ledger(case: &Case, stock: &Stock<'_>) -> Result<()> {
    let mut auth = stock.admin.clone();
    let mut fields = stock.fields();
    let warehouse = WarehouseApi { session: stock.session, token: &stock.admin };
    let token_version;
    if matches!(case.id.as_str(), "TC_623" | "TC_628" | "TC_2368" | "TC_2369") {
        let other = warehouse.create_warehouse("IT-TWO", &warehouse.root_id()?)?;
        let other_id = text(&other, "id")?;
        stock.session.seed_stock(other_id, &stock.sku, "11")?;
        if case.id == "TC_2368" {
            let user_id =
                provision_account(stock.session, &stock.admin, "it-stock-detail", &["stock_balance:detail"])?;
            stock.set_scope(&user_id, "stock_balance", "detail", &[other_id])?;
            auth = stock.session.login("it-stock-detail", stock.session.admin_password())?;
        }
        if case.id == "TC_2369" {
            let user =
                provision_account(stock.session, &stock.admin, "it-stock-reader", &["stock_movement:list"])?;
            stock.set_scope(&user, "stock_movement", "list", &[&stock.warehouse])?;
            auth = stock.session.login("it-stock-reader", stock.session.admin_password())?;
            let first = data(stock.session, &auth, &format!("{MOVEMENTS}?page=1&page_size=10"))?;
            token_version = text(&first, "scope_version")?.to_owned();
            let items = array(&first, "items")?;
            must(
                items.iter().any(|row| row["warehouse_id"] == stock.warehouse),
                "first page omitted originally authorized stock",
            )?;
            stock.set_scope(&user, "stock_movement", "list", &[other_id])?;
            let new_page = data(stock.session, &auth, &format!("{MOVEMENTS}?page=1&page_size=10"))?;
            must(
                text(&new_page, "scope_version")? != token_version,
                "scope change did not take effect in fixture",
            )?;
            fields.push(("stale_scope_version", &token_version));
        }
    }
    if case.id == "TC_2367" {
        provision_account(stock.session, &stock.admin, "it-stock-no-scope", &["stock_balance:list"])?;
        auth = stock.session.login("it-stock-no-scope", stock.session.admin_password())?;
    }
    let pending = if case.id == "TC_626" {
        stock.configure_approval()?;
        Some(stock.draft(ADJUSTMENT_NO, 1)?)
    } else {
        None
    };
    let response = exercise(case, stock.session, &auth, &fields)?;
    let body = &response["data"];
    match case.id.as_str() {
        "TC_623" => {
            expect_field(&response, "success", &json!(true))?;
            page(body, 1, 10, 1)?;
            let row = &body["items"][0];
            expect_field(row, "id", &json!(stock.balance))?;
            expect_field(row, "warehouse_id", &json!(stock.warehouse))?;
            expect_field(row, "sku_id", &json!(stock.sku))?;
            expect_field(row, "available_quantity", &json!("5"))
        },
        "TC_624" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(body, "items", &json!([]))?;
            expect_field(body, "total", &json!(0))
        },
        "TC_625" | "TC_2369" => {
            failure(&response, "DATA_SCOPE_CHANGED")?;
            check_message(&response, "第一页")
        },
        "TC_626" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(&body["balance"], "id", &json!(stock.balance))?;
            let rows = array(body, "recent_movements")?;
            must(
                rows.len() <= 8
                    && rows.iter().any(|row| row["id"].as_str() == stock.movement.as_deref())
                    && rows
                        .iter()
                        .all(|row| row["warehouse_id"] == stock.warehouse && row["sku_id"] == stock.sku),
                "recent movements do not match the balance or its eight-movement cap",
            )?;
            expect_field(body, "active_reservations", &json!([]))?;
            let pending = pending.ok_or("missing pending adjustment fixture")?;
            let rows = array(body, "pending_adjustments")?;
            must(
                rows.len() == 1 && rows[0]["id"] == pending["adjustment"]["id"],
                "balance omitted its pending adjustment",
            )
        },
        "TC_628" => {
            expect_field(&response, "success", &json!(true))?;
            page(body, 1, 10, 1)?;
            let rows = array(body, "items")?;
            must(
                rows.first().and_then(|row| row["id"].as_str()) == stock.movement.as_deref()
                    && rows.iter().all(|row| {
                        row["warehouse_id"] == stock.warehouse
                            && row["direction"] == "INCREASE"
                            && row["occurred_at"]
                                .as_i64()
                                .is_some_and(|seconds| (1795000000..=1797000000).contains(&seconds))
                    })
                    && rows
                        .windows(2)
                        .all(|pair| pair[0]["occurred_at"].as_i64() >= pair[1]["occurred_at"].as_i64()),
                "movements did not match warehouse, direction, interval and order",
            )
        },
        "TC_2367" => {
            expect_field(&response, "success", &json!(true))?;
            expect_field(body, "items", &json!([]))?;
            expect_field(body, "total", &json!(0))?;
            expect_field(body, "empty_reason", &json!("no_scope"))
        },
        "TC_2368" => {
            failure(&response, "NOT_FOUND")?;
            expect_field(&response, "data", &Value::Null)
        },
        _ => unreachable!(),
    }
}

fn draft_case(case: &Case, stock: &Stock<'_>) -> Result<()> {
    if case.id != "TC_637" {
        stock.configure_approval()?;
    }
    let fields = stock.fields();
    match case.id.as_str() {
        "TC_634" => {
            let response = exercise(case, stock.session, &stock.admin, &fields)?;
            expect_field(&response, "success", &json!(true))?;
            verify_draft(&response["data"], stock, ADJUSTMENT_NO, 1)?;
            let persisted = stock.detail(text(&response["data"]["adjustment"], "id")?)?;
            verify_draft(&persisted, stock, ADJUSTMENT_NO, 1)
        },
        "TC_637" | "TC_2372" | "TC_2373" | "TC_2374" => {
            let mut fields = fields;
            let stale;
            if case.id == "TC_2372" {
                stale = stock
                    .balance_version
                    .parse::<u64>()?
                    .checked_sub(1)
                    .filter(|v| *v > 0)
                    .ok_or("CSV_BLOCKED requires a stock balance with a prior version")?
                    .to_string();
                fields.push(("stale_balance_version", &stale));
            }
            let response = exercise(case, stock.session, &stock.admin, &fields)?;
            let (code, message) = match case.id.as_str() {
                "TC_637" => ("APPROVAL_PROCESS_NOT_CONFIGURED", ""),
                "TC_2372" => ("CONFLICT", "库存余额"),
                "TC_2373" => ("INVALID_REQUEST", "维度"),
                _ => ("BUSINESS_RULE_BLOCKED", "增加"),
            };
            failure(&response, code)?;
            if !message.is_empty() {
                check_message(&response, message)?;
            }
            expect_field(
                &stock.get(&format!("{ADJUSTMENTS}?warehouse_id={}", stock.warehouse))?,
                "total",
                &json!(0),
            )?;
            let registered = stock.get(&format!(
                "/admin/business-documents?document_type=stock_adjustment&document_no={ADJUSTMENT_NO}"
            ))?;
            expect_field(&registered, "total", &json!(0))
        },
        _ => {
            let created = stock.draft(ADJUSTMENT_NO, 1)?;
            let id = text(&created["adjustment"], "id")?.to_owned();
            let mut draft = stock.detail(&id)?;
            if case.id == "TC_641" {
                stock.send("PUT", &format!("{ADJUSTMENTS}/{id}"), Some(&json!({
                    "version":"1", "note":"原有效版本更正", "lines":[{"line_id":draft["lines"][0]["id"],"quantity":"2","direction":"INCREASE"}],
                })))?;
                draft = stock.detail(&id)?;
                must(
                    draft["adjustment"]["version"].as_u64().is_some_and(|v| v > 1)
                        || text(&draft["adjustment"], "version")
                            .ok()
                            .and_then(|v| v.parse::<u64>().ok())
                            .is_some_and(|v| v > 1),
                    "stale-write fixture did not advance the version",
                )?;
            }
            let other = if case.id == "TC_2378" {
                let other = stock.draft("IT-OTHER-ADJUST", 1)?;
                Some(stock.detail(text(&other["adjustment"], "id")?)?)
            } else {
                None
            };
            let version = version(&draft["adjustment"])?;
            let mut fields = fields;
            fields.extend([
                ("adjustment_id", id.as_str()),
                ("adjustment_line_id", text(&draft["lines"][0], "id")?),
                ("adjustment_version", &version),
            ]);
            if let Some(other) = &other {
                fields.push(("other_adjustment_line_id", text(&other["lines"][0], "id")?));
            }
            let token = if case.id == "TC_2376" {
                let user = provision_account(
                    stock.session,
                    &stock.admin,
                    "it-stock-editor",
                    &["stock_adjustment:update"],
                )?;
                let warehouse = WarehouseApi { session: stock.session, token: &stock.admin };
                let other = warehouse.create_warehouse("IT-OUTSIDE-EDIT", &warehouse.root_id()?)?;
                stock.set_scope(&user, "stock_adjustment", "update", &[text(&other, "id")?])?;
                stock.session.login("it-stock-editor", stock.session.admin_password())?
            } else {
                stock.admin.clone()
            };
            let response = exercise(case, stock.session, &token, &fields)?;
            let data = &response["data"];
            match case.id.as_str() {
                "TC_632" => {
                    expect_field(&response, "success", &json!(true))?;
                    page(data, 1, 10, 1)?;
                    expect_field(&data["items"][0], "id", &json!(id))?;
                    expect_field(&data["items"][0], "status", &json!("DRAFT"))
                },
                "TC_638" => {
                    expect_field(&response, "success", &json!(true))?;
                    expect_field(&data["adjustment"], "id", &json!(id))?;
                    verify_draft(data, stock, ADJUSTMENT_NO, 1)
                },
                "TC_640" => {
                    expect_field(&response, "success", &json!(true))?;
                    expect_field(data, "id", &json!(id))?;
                    let changed = stock.detail(&id)?;
                    must(
                        changed["adjustment"]["version"] != draft["adjustment"]["version"],
                        "update did not advance the stock adjustment version",
                    )?;
                    expect_field(&changed["adjustment"], "note", &json!("补充盘点说明"))?;
                    expect_field(&changed["lines"][0], "quantity", &json!("3"))
                },
                "TC_641" | "TC_2375" | "TC_2376" | "TC_2378" => {
                    failure(
                        &response,
                        match case.id.as_str() {
                            "TC_2376" => "NOT_FOUND",
                            "TC_2378" => "BUSINESS_RULE_BLOCKED",
                            _ => "CONFLICT",
                        },
                    )?;
                    if case.id == "TC_2376" {
                        expect_field(&response, "data", &Value::Null)?;
                    }
                    verify_unchanged(&draft, &stock.detail(&id)?)?;
                    if case.id == "TC_2375" {
                        expect_field(
                            &stock.get(&format!("{ADJUSTMENTS}?warehouse_id={}", stock.warehouse))?,
                            "total",
                            &json!(1),
                        )?;
                    }
                    if let Some(other) = &other {
                        verify_unchanged(other, &stock.detail(text(&other["adjustment"], "id")?)?)?;
                    }
                    Ok(())
                },
                _ => unreachable!(),
            }
        },
    }
}

fn approval_case(case: &Case, stock: &Stock<'_>) -> Result<()> {
    let approver = stock.configure_approval()?;
    let created = stock.draft(ADJUSTMENT_NO, if case.id == "TC_2380" { 2 } else { 1 })?;
    let id = text(&created["adjustment"], "id")?.to_owned();
    let mut draft = stock.detail(&id)?;
    let key = "it-stock-submit";
    let cancel_key = "it-stock-cancel";
    if matches!(case.id.as_str(), "TC_2383" | "TC_2384") {
        let started = stock.submit(&draft, "it-stock-initial")?;
        let rejected_instance = text(&started["approval"]["instance"], "id")?.to_owned();
        let decision = stock.session.login(&approver, stock.session.admin_password())?;
        stock.decide(&decision, &started, "REJECT", "数量依据不足，重新盘点", "it-stock-reject")?;
        draft = stock.detail(&id)?;
        expect_field(&draft["adjustment"], "status", &json!("REJECTED"))?;
        let vars = Stock::submit_fields(stock, &draft, key)?;
        let response = exercise(case, stock.session, &stock.admin, &vars)?;
        if case.id == "TC_2383" {
            failure(&response, "BUSINESS_RULE_BLOCKED")?;
            return verify_unchanged(&draft, &stock.detail(&id)?);
        }
        expect_field(&response, "success", &json!(true))?;
        let new = &response["data"];
        let current = text(&new["approval"]["instance"], "id")?;
        must(current != rejected_instance, "resubmit returned the rejected instance")?;
        expect_field(&new["adjustment"], "adjustment_no", &json!(ADJUSTMENT_NO))?;
        let old_history =
            stock.get(&format!("/admin/approval-instances/{rejected_instance}/history?limit=50"))?;
        must(
            array(&old_history, "items")?.iter().any(|row| row["result"] == "REJECTED"),
            "rejected instance history disappeared",
        )?;
        let material = stock.get(&format!("/admin/approval-instances/{current}/materials"))?.to_string();
        return must(
            material.contains("重新提交说明") && material.contains("盘点依据已补齐"),
            "frozen approval materials omitted the resubmission reason",
        );
    }
    let mut fields = stock.submit_fields(&draft, key)?;
    let wrong_subject;
    if case.id == "TC_2379" {
        wrong_subject =
            (text(&draft["approval"]["submit_command"], "expected_subject_version")?.parse::<u64>()? + 1)
                .to_string();
        fields.push(("mismatched_subject_version", &wrong_subject));
    }
    if case.id == "TC_2382" {
        let donor = stock.draft("IT-INTERVENING-ADJUST", 1)?;
        let started = stock.submit(&donor, "it-stock-intervening")?;
        let decision = stock.session.login(&approver, stock.session.admin_password())?;
        stock.decide(&decision, &started, "APPROVE", "核准实际盘点", "it-stock-approve")?;
        let balance = stock.get(&format!("/admin/stock-balances/{}", stock.balance))?;
        must(
            balance["balance"]["version"] != stock.balance_version,
            "fixture approval did not advance the balance version",
        )?;
        fields.push(("stale_balance_version", &stock.balance_version));
    }
    if matches!(case.id.as_str(), "TC_643" | "TC_2379" | "TC_2380" | "TC_2381" | "TC_2382") {
        let response = exercise(case, stock.session, &stock.admin, &fields)?;
        if case.id == "TC_643" {
            expect_field(&response, "success", &json!(true))?;
            verify_submitted(&response["data"])?;
            return verify_submitted(&stock.detail(&id)?);
        }
        let code = match case.id.as_str() {
            "TC_2380" => "BUSINESS_RULE_BLOCKED",
            "TC_2381" => "INVALID_REQUEST",
            _ => "CONFLICT",
        };
        failure(&response, code)?;
        if case.id == "TC_2380" {
            check_message(&response, "全部")?;
            check_message(&response, "明细")?;
        }
        if case.id == "TC_2381" {
            check_message(&response, "重复")?;
        }
        return verify_unchanged(&draft, &stock.detail(&id)?);
    }
    let started = stock.submit(&draft, key)?;
    let instance = &started["approval"]["instance"];
    let instance_id = text(instance, "id")?;
    match case.id.as_str() {
        "TC_644" | "TC_646" | "TC_647" | "TC_2385" => {
            let response = exercise(case, stock.session, &stock.admin, &fields)?;
            match case.id.as_str() {
                "TC_644" | "TC_646" => {
                    expect_field(&response, "success", &json!(true))?;
                    expect_field(&response["data"]["approval"]["instance"], "id", &json!(instance_id))?;
                },
                "TC_647" => failure(&response, "NOT_FOUND")?,
                "TC_2385" => failure(&response, "APPROVAL_IDEMPOTENCY_PAYLOAD_CONFLICT")?,
                _ => unreachable!(),
            }
            expect_field(&stock.detail(&id)?["approval"]["instance"], "id", &json!(instance_id))?;
            let instances = stock.get(&format!("/admin/approval-instances?view=started&document_type=stock_adjustment&q={ADJUSTMENT_NO}&limit=20"))?;
            must(array(&instances, "items")?.len() == 1, "original approval should be the only instance")
        },
        "TC_2377" => {
            let mut fields = fields;
            let started_version = version(&started["adjustment"])?;
            fields.retain(|(name, _)| *name != "adjustment_version");
            fields.push(("adjustment_version", &started_version));
            let response = exercise(case, stock.session, &stock.admin, &fields)?;
            failure(&response, "BUSINESS_RULE_BLOCKED")?;
            verify_unchanged(&started, &stock.detail(&id)?)
        },
        "TC_649" | "TC_650" | "TC_2386" | "TC_2387" => {
            let before = stock.detail(&id)?;
            let values = &before["approval"]["cancel_command"];
            let vars = [
                ("adjustment_id", id.as_str()),
                ("adjustment_version", text(values, "expected_version")?),
                ("instance_id", text(values, "approval_process_instance_id")?),
                ("subject_version", text(values, "expected_subject_version")?),
                ("instance_version", text(values, "expected_instance_version")?),
                ("execution_version", text(values, "expected_execution_version")?),
                ("task_version", text(values, "expected_task_version")?),
                ("request_key", cancel_key),
            ];
            let initial = if case.id == "TC_2387" {
                let path = format!("{ADJUSTMENTS}/{id}/cancel-approval");
                let mut payload = values.clone();
                payload["idempotency_key"] = json!(cancel_key);
                payload["reason"] = json!("发现库存盘点依据需要补充");
                Some(stock.send("POST", &path, Some(&payload))?)
            } else {
                None
            };
            let response = exercise(case, stock.session, &stock.admin, &vars)?;
            if case.id == "TC_650" || case.id == "TC_2386" {
                failure(&response, if case.id == "TC_650" { "INVALID_REQUEST" } else { "CONFLICT" })?;
                if case.id == "TC_650" {
                    check_message(&response, "撤回原因")?;
                }
                return verify_unchanged(&before, &stock.detail(&id)?);
            }
            expect_field(&response, "success", &json!(true))?;
            expect_field(&response["data"], "status", &json!("DRAFT"))?;
            if let Some(initial) = initial {
                expect_field(&response["data"], "version", &initial["version"])?;
            }
            let instance = stock.get(&format!("/admin/approval-instances/{instance_id}"))?;
            expect_field(&instance, "status", &json!("CANCELLED"))?;
            let view = stock.detail(&id)?;
            expect_field(&view["adjustment"], "status", &json!("DRAFT"))?;
            must(
                view["approval"]["cancel_command"].is_null(),
                "cancelled approval still exposes an open task command",
            )
        },
        _ => unreachable!(),
    }
}

pub(in crate::cases) struct Stock<'a> {
    pub(in crate::cases) session: &'a TestSession,
    pub(in crate::cases) admin: String,
    pub(in crate::cases) warehouse: String,
    sku: String,
    other_sku: String,
    pub(in crate::cases) balance: String,
    pub(in crate::cases) balance_version: String,
    movement: Option<String>,
}

impl<'a> Stock<'a> {
    pub(in crate::cases) fn new(session: &'a TestSession) -> Result<Self> {
        let admin = session.login_admin()?;
        let warehouse_api = WarehouseApi { session, token: &admin };
        let warehouse_data =
            warehouse_api.create_warehouse("IT-STOCK-WAREHOUSE", &warehouse_api.root_id()?)?;
        let warehouse = text(&warehouse_data, "id")?.to_owned();
        let [sku, other_sku]: [String; 2] = warehouse_api
            .create_skus(&["库存试验主商品", "库存对照商品"])?
            .try_into()
            .map_err(|_| "expected two fixture SKUs")?;
        let stock = session.seed_stock(&warehouse, &sku, "5")?;
        Ok(Self {
            session,
            admin,
            warehouse,
            sku,
            other_sku,
            balance: stock.balance_id,
            balance_version: stock.version,
            movement: stock.movement_id,
        })
    }

    fn fields(&self) -> Vec<(&str, &str)> {
        vec![
            ("warehouse_id", &self.warehouse),
            ("sku_id", &self.sku),
            ("different_sku_id", &self.other_sku),
            ("unmatched_sku_id", &self.other_sku),
            ("balance_id", &self.balance),
            ("outside_scope_balance_id", &self.balance),
            ("balance_version", &self.balance_version),
            ("adjustment_no", ADJUSTMENT_NO),
        ]
    }

    pub(in crate::cases) fn configure_approval(&self) -> Result<String> {
        let approver_name = "it-stock-approver";
        let approver = provision_account(
            self.session,
            &self.admin,
            approver_name,
            &["approval_instance:read", "approval_instance:decide", "stock_adjustment:detail"],
        )?;
        self.set_scope(&approver, "stock_adjustment", "detail", &[&self.warehouse])?;
        publish_single_node_approval(self.session, &self.admin, "stock_adjustment", &approver)
            .map_err(|e| format!("CSV_BLOCKED inventory approval fixture could not publish: {e}"))?;
        Ok(approver_name.into())
    }

    pub(in crate::cases) fn set_scope(
        &self,
        user: &str,
        resource: &str,
        action: &str,
        warehouses: &[&str],
    ) -> Result<()> {
        let path = format!("/admin/person-data-scopes/{user}");
        let scope = self.get(&path)?;
        self.send("PUT", &path, Some(&json!({
            "resource":resource, "actions":[action], "expected_policy_version":scope["policy_version"],
            "grants":[{"actions":[action], "terms":[{
                "scope_type":"organization","target_dimension":"warehouse","target_mode":"explicit","scope_targets":warehouses
            }]}],
        })))?;
        Ok(())
    }

    pub(in crate::cases) fn get(&self, path: &str) -> Result<Value> {
        data(self.session, &self.admin, path)
    }

    fn send(&self, method: &str, path: &str, payload: Option<&Value>) -> Result<Value> {
        let response = self.session.request(method, path, Some(&self.admin), payload, 200)?;
        expect_field(&response, "success", &json!(true))?;
        Ok(response["data"].clone())
    }

    pub(in crate::cases) fn draft(&self, number: &str, count: usize) -> Result<Value> {
        let lines = vec![json!({"sku_id": self.sku,"quantity":"2","direction":"INCREASE"}); count];
        self.send("POST", ADJUSTMENTS, Some(&json!({
            "adjustment_no":number, "balance_id":self.balance, "expected_balance_version":self.balance_version,
            "warehouse_id":self.warehouse, "reason_type":"STOCK_GAIN", "lines":lines,
            "note":"盘点确认", "occurred_at":1796000000,
        }))).map_err(|error| format!("CSV_BLOCKED could not create the adjustment prerequisite: {error}").into())
    }

    pub(in crate::cases) fn detail(&self, id: &str) -> Result<Value> {
        self.get(&format!("{ADJUSTMENTS}/{id}"))
    }

    fn submit_fields<'b>(&'b self, draft: &'b Value, key: &'b str) -> Result<Vec<(&'b str, &'b str)>> {
        let mut vars = self.fields();
        let command = &draft["approval"]["submit_command"];
        vars.extend([
            ("adjustment_id", text(&draft["adjustment"], "id")?),
            ("adjustment_version", text(command, "expected_version")?),
            ("subject_version", text(command, "expected_subject_version")?),
            ("adjustment_line_id", text(&draft["lines"][0], "id")?),
            ("request_key", key),
        ]);
        Ok(vars)
    }

    pub(in crate::cases) fn submit(&self, draft: &Value, key: &str) -> Result<Value> {
        let command = &draft["approval"]["submit_command"];
        let id = text(&draft["adjustment"], "id")?;
        let rows: Vec<_> = array(draft, "lines")?
            .iter()
            .map(|row| {
                json!({
                    "line_id":row["id"],"quantity":"3","direction":"INCREASE"
                })
            })
            .collect();
        self.send("POST", &format!("{ADJUSTMENTS}/{id}/submit"), Some(&json!({
            "expected_version":command["expected_version"], "expected_subject_version":command["expected_subject_version"],
            "reason_type":"STOCK_GAIN", "lines":rows, "balances":[{"balance_id":self.balance,"expected_version":self.balance_version}],
            "note":"复核确认多出三件","occurred_at":1796000000,"idempotency_key":key,
        }))).map_err(|error| format!("CSV_BLOCKED could not submit the required stock adjustment: {error}").into())
    }

    pub(in crate::cases) fn decide(
        &self,
        token: &str,
        started: &Value,
        decision: &str,
        reason: &str,
        key: &str,
    ) -> Result<()> {
        let instance = &started["approval"]["instance"];
        let result = self
            .session
            .request(
                "POST",
                "/admin/approval-decisions",
                Some(token),
                Some(&json!({
                    "work_item_id":text(instance,"current_task_id")?, "decision":decision,
                    "expected_task_version":text(instance,"current_task_version")?,
                    "idempotency_key":key,"reason":reason,
                })),
                200,
            )
            .map_err(|error| format!("CSV_BLOCKED prerequisite stock approval decision failed: {error}"))?;
        expect_field(&result, "success", &json!(true))
    }
}

fn verify_draft(value: &Value, stock: &Stock<'_>, number: &str, count: usize) -> Result<()> {
    expect_field(&value["adjustment"], "adjustment_no", &json!(number))?;
    expect_field(&value["adjustment"], "status", &json!("DRAFT"))?;
    expect_field(&value["adjustment"], "warehouse_id", &json!(stock.warehouse))?;
    let lines = array(value, "lines")?;
    must(
        lines.len() == count
            && lines.iter().all(|line| {
                line["sku_id"] == stock.sku && line["quantity"] == "2" && line["direction"] == "INCREASE"
            }),
        "stock draft did not persist the expected balance lines",
    )?;
    text(&value["approval"]["definition"], "id")?;
    expect_field(value, "posted_movements", &json!([]))
}

fn verify_submitted(value: &Value) -> Result<()> {
    expect_field(&value["adjustment"], "status", &json!("IN_APPROVAL"))?;
    text(&value["approval"]["instance"], "id")?;
    expect_field(value, "posted_movements", &json!([]))
}

fn verify_unchanged(before: &Value, after: &Value) -> Result<()> {
    for key in ["adjustment", "lines", "posted_movements"] {
        expect_field(after, key, &before[key])?;
    }
    expect_field(&after["approval"], "instance", &before["approval"]["instance"])
}

fn page(value: &Value, page: u64, size: u64, total: u64) -> Result<()> {
    expect_field(value, "page", &json!(page))?;
    expect_field(value, "page_size", &json!(size))?;
    expect_field(value, "total", &json!(total))?;
    text(value, "scope_version")?;
    Ok(())
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("missing nonempty {key}: {value}").into())
}

fn version(value: &Value) -> Result<String> {
    value["version"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| value["version"].as_u64().map(|v| v.to_string()))
        .ok_or_else(|| "fixture omitted a version".into())
}

fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value]> {
    value[key].as_array().map(Vec::as_slice).ok_or_else(|| format!("missing array {key}").into())
}

fn must(condition: bool, message: &str) -> Result<()> {
    if condition { Ok(()) } else { Err(message.to_owned().into()) }
}

const CONTRACTS: &[(&str, &str)] = &[
    (
        "TC_623",
        "success=true，status=200，data.items 仅含仓库范围内匹配仓库、SKU 且可用量大于零的余额，返回 scope_version",
    ),
    ("TC_624", "success=true，status=200，data.items=[]，data.total=0"),
    ("TC_625", "前置为账号有仓库数据范围，code=DATA_SCOPE_CHANGED，提示从第一页刷新"),
    (
        "TC_626",
        "success=true，status=200，data.balance.id 匹配，recent_movements 最多 8 条，active_reservations 及 pending_adjustments 与该余额关联",
    ),
    (
        "TC_628",
        "success=true，status=200，data.items 仅含授权仓库内的区间入库流水，occurred_at 倒序，并返回 scope_version",
    ),
    ("TC_632", "success=true，status=200，data.items 仅含授权仓库匹配的草稿，返回 scope_version 和分页信息"),
    (
        "TC_634",
        "success=true，status=200，前置为可用库存维度且已发布审批流程，data.adjustment.status=DRAFT，返回行明细和绑定的审批定义，无过账流水",
    ),
    (
        "TC_637",
        "前置为该单据类型需要审批且无发布版，code=APPROVAL_PROCESS_NOT_CONFIGURED，无调整单、明细和绑定落库",
    ),
    (
        "TC_638",
        "success=true，status=200，返回 adjustment、lines、posted_movements、approval，且与指定调整单匹配",
    ),
    ("TC_640", "success=true，status=200，返回原单标识与新版本，回读详情可见更新后的数量和说明"),
    ("TC_641", "前置为草稿版本大于 1，code=CONFLICT，原明细和说明保持原值"),
    (
        "TC_643",
        "success=true，status=200，前置为可提交草稿且 CAS 版本匹配，data.adjustment.status=IN_APPROVAL，approval.instance.id 非空，posted_movements=[]",
    ),
    (
        "TC_644",
        "success=true，status=200，将首次成功提交的账号、幂等键及原载荷原样重放，返回与首次相同的审批实例，未生成第二个实例",
    ),
    ("TC_646", "success=true，status=200，前置为该键已成功提交，data.approval.instance.id 与原实例一致"),
    ("TC_647", "code=NOT_FOUND，未将其他键的已提交状态当成本次结果"),
    (
        "TC_649",
        "success=true，status=200，版本取审批和单据最新撤回令牌，data.status=DRAFT，回读旧实例已取消且开放任务关闭",
    ),
    ("TC_650", "code=INVALID_REQUEST，提示填写撤回原因，审批和单据状态保持原值"),
    (
        "TC_2367",
        "前置为有效账号及库存列表资格且无授权仓库范围，data.items=[]，total=0，empty_reason=no_scope",
    ),
    ("TC_2368", "使用有库存详情功能资格但无目标仓库范围的账号，code=NOT_FOUND，data=null"),
    (
        "TC_2369",
        "读取第一页后修改仓库授权范围，第二页保留第一页范围版本，code=DATA_SCOPE_CHANGED，提示从第一页刷新",
    ),
    ("TC_2372", "前置为余额和仓库均有权，code=CONFLICT，提示库存余额已变化，无草稿或审批绑定落库"),
    (
        "TC_2373",
        "前置为仓库、余额版本均匹配且另一 SKU 有效，code=INVALID_REQUEST，提示调整单与余额维度不一致",
    ),
    ("TC_2374", "code=BUSINESS_RULE_BLOCKED，提示盘盈调整方向应为增加，未写入草稿"),
    ("TC_2375", "前置为同编号的库存调整单已经存在，其他数据合法，code=CONFLICT，只有原调整单与明细保留"),
    ("TC_2376", "前置为账号有编辑功能但仓库或源对象不在范围内，code=NOT_FOUND，data=null，调整单无修改"),
    (
        "TC_2377",
        "前置为有编辑范围、状态 IN_APPROVAL、版本匹配，code=BUSINESS_RULE_BLOCKED，原调整说明和明细不变",
    ),
    ("TC_2378", "前置为当前草稿且版本匹配，code=BUSINESS_RULE_BLOCKED，本单与另一单的明细均未改动"),
    ("TC_2379", "前置为草稿版本有效但主题版本不等于详情下发的本次提交版本，code=CONFLICT，无审批实例启动"),
    (
        "TC_2380",
        "前置为草稿有两条持久化明细但请求只包含一条，其他字段合法，code=BUSINESS_RULE_BLOCKED，提示提交必须包含全部明细",
    ),
    (
        "TC_2381",
        "前置为首次提交且当前余额版本正确，code=INVALID_REQUEST，提示余额版本行不得重复，草稿和库存未改变",
    ),
    ("TC_2382", "前置为单据与主题版本都有效，code=CONFLICT，草稿状态和审批实例数量保持原值"),
    (
        "TC_2383",
        "前置为原单有 REJECTED 审批实例，使用当前提交令牌和有效余额，code=BUSINESS_RULE_BLOCKED，原单仍为 REJECTED",
    ),
    (
        "TC_2384",
        "前置为原单已驳回、版本有效，沿用调整单编号，生成不同于原审批的实例，冻结材料记录说明，原驳回历史保留",
    ),
    (
        "TC_2385",
        "前置为同请求键、同主题版本和同账号已经提交，code=APPROVAL_IDEMPOTENCY_PAYLOAD_CONFLICT，发送后仍只有原审批实例",
    ),
    (
        "TC_2386",
        "前置为原提交人、审批仍运行且有开放任务，其他版本匹配，code=CONFLICT，审批及开放任务维持原状态",
    ),
    (
        "TC_2387",
        "前置为同账号已成功撤回且保有回读资格，按原版本、原因和幂等键重放，返回同一草稿版本，无额外撤回审计或任务变更",
    ),
];
