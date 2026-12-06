use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

use super::fixtures::{SalesFixture, UNIT_CODE};
use super::selection_flow::{field_error, single};
use super::{array, data_request, documented_case, documented_request, request, text, version};

const CHANGES: &str = "/admin/sales-change-orders";
const SALE_NUMBER: &str = "IT-SALES-CHANGE-SOURCE";
const CASE_KEY: &str = "it-sales-change-csv";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let sales = if case.id == "TC_1176" {
        let documented: Value = serde_json::from_str(&case.payload)?;
        let name = text(&documented["lines"][0], "item_name_snapshot")?;
        SalesFixture::new_with_product_name(session, name)?
    } else {
        SalesFixture::new(session)?
    };
    let mut source = sales.create_effective(SALE_NUMBER, 1)?;
    let purchase_before = if case.id == "TC_2966" {
        use crate::cases::finance::physical_purchase::PhysicalSourcing;
        let sourcing = PhysicalSourcing::for_sale(&sales, &source)?;
        let purchase = sourcing.pending("it-review-no-impact-source-purchase")?;
        let decision = purchase.approve(&purchase.decision("it-review-no-impact-purchase-approval")?)?;
        expect_field(&decision, "instance_status", &json!("APPROVED"))?;
        let before = purchase.recent_order()?;
        expect_field(&before, "status", &json!("EFFECTIVE"))?;
        Some(before)
    } else {
        None
    };
    if purchase_before.is_some() {
        source = sales.order(text(&source, "id")?)?;
    }
    let sale_id = text(&source, "id")?;
    let line = text(single(&source, "lines")?, "id")?;
    let approver = configure(&sales)?;
    let first = documented_case("sales_review", "TC_1166")?;
    let create_vars = [("sales_order_id", sale_id), ("idempotency_key", CASE_KEY)];
    if case.id == "TC_1167" {
        let response = documented_request(session, case, &sales.base.token, &create_vars)?;
        field_error(&response, "sales_order_id")?;
        return expect_field(&list_for_sale(&sales, sale_id)?, "total", &json!(0));
    }
    let created = documented_request(session, &first, &sales.base.token, &create_vars)?["data"].clone();
    let change_id = text(&created, "id")?;
    let change = Change { sales: &sales, id: change_id, source: sale_id, line, approver: &approver };
    expect_field(&created, "status", &json!("DRAFT"))?;
    expect_field(&created, "sales_order_id", &json!(sale_id))?;
    expect_field(&created, "base_revision_id", &source["current_revision_id"])?;
    if case.id == "TC_1166" {
        let stored = change.detail()?;
        expect_field(&stored, "status", &json!("DRAFT"))?;
        return expect_field(&stored, "base_revision_id", &created["base_revision_id"]);
    }
    if case.id == "TC_2963" {
        let second = sales.create_effective("IT-OTHER-SALES-CHANGE-SOURCE", 1)?;
        let second_id = text(&second, "id")?;
        documented_request(
            session,
            &first,
            &sales.base.token,
            &[("sales_order_id", second_id), ("idempotency_key", "it-other-sales-change")],
        )?;
        let result = documented_request(session, case, &sales.base.token, &create_vars)?;
        expect_field(&result["data"], "total", &json!(1))?;
        let row = single(&result["data"], "items")?;
        expect_field(row, "id", &json!(change_id))?;
        return expect_field(row, "sales_order_id", &json!(sale_id));
    }
    if case.id == "TC_2964" {
        change.save_quantity("2")?;
        let submitted = change.submit("it-sales-change-advance-original")?;
        check_submission(&submitted)?;
        change.decide("APPROVE", None, "it-sales-change-approve-fixture", 200)?;
        let revision = sales.order(sale_id)?;
        let revisions = array(&revision, "revisions")?;
        if revisions.len() != 2 || revisions[1]["id"] != source["current_revision_id"] {
            return Err(format!("expected current and historical source revisions, got {revisions:?}").into());
        }
        let result = change.documented(case, 1, 1, &[("prior_sales_revision_no", "1")])?;
        expect_field(&result, "code", &json!("CONFLICT"))?;
        return expect_field(&list_for_sale(&sales, sale_id)?, "total", &json!(1));
    }
    let initial = change.draft()?;
    let stale = version(&initial)?;
    let stale_copy = copy_version(&initial)?;
    if matches!(
        case.id.as_str(),
        "TC_1169" | "TC_1173" | "TC_2965" | "TC_2966" | "TC_2967" | "TC_2969" | "TC_2970"
    ) {
        change.save_quantity("2")?;
    }
    if matches!(case.id.as_str(), "TC_1173" | "TC_2967") {
        let submitted = change.submit("it-sales-change-first-round")?;
        check_submission(&submitted)?;
    }
    let rejected = if case.id == "TC_2967" {
        change.decide("REJECT", Some("请补充数量依据"), "it-sales-change-reject-first", 200)?;
        let detail = change.detail()?;
        expect_field(&detail, "status", &json!("REJECTED"))?;
        change.save_quantity("3")?;
        Some(detail)
    } else {
        None
    };
    let before = change.detail()?;
    let saved = if matches!(
        case.id.as_str(),
        "TC_1176" | "TC_1177" | "TC_2965" | "TC_2966" | "TC_2969" | "TC_2970"
    ) {
        Some(change.draft()?)
    } else {
        None
    };
    let result = change.documented(case, stale, stale_copy, &[])?;
    let data = &result["data"];
    let after = change.detail()?;
    match case.id.as_str() {
        "TC_1168" => {
            expect_field(data, "id", &json!(change_id))?;
            expect_field(data, "status", &json!("DRAFT"))?;
            expect_field(data, "version", &before["version"])
        },
        "TC_1169" | "TC_2966" => {
            check_submission(data)?;
            check_stored(&after, data)?;
            let current = sales.order(sale_id)?;
            expect_field(&current, "current_revision_id", &source["current_revision_id"])?;
            expect_field(&current, "purchase_order_count", &source["purchase_order_count"])?;
            if let Some(before) = &purchase_before {
                let id = text(before, "id")?;
                let after = sales.base.request("GET", &format!("/admin/purchase-orders/{id}"), None)?;
                for field in ["status", "version", "current_revision_id"] {
                    expect_field(&after, field, &before[field])?;
                }
            }
            expect_field(&data["procurement"], "total", &json!(0))
        },
        "TC_2967" => {
            check_submission(data)?;
            let rejected = rejected.ok_or("missing rejected prior approval")?;
            expect_field(data, "id", &rejected["id"])?;
            let previous = &rejected["approval"]["instance"];
            let next = &data["approval"]["instance"];
            let sequence = text(previous, "subject_version")?.parse::<u64>()?;
            expect_field(next, "subject_version", &json!((sequence + 1).to_string()))?;
            if data["current_submission_id"] == rejected["current_submission_id"]
                || next["id"] == previous["id"]
            {
                return Err("resubmission reused the previous frozen target or approval instance".into());
            }
            check_stored(&after, data)
        },
        "TC_1171" => {
            expect_field(data, "status", &json!("VOIDED"))?;
            check_stored(&after, data)
        },
        "TC_1173" => {
            expect_field(data, "status", &json!("DRAFT"))?;
            expect_field(&data["approval"]["instance"], "status", &json!("CANCELLED"))?;
            check_stored(&after, data)
        },
        "TC_1175" => {
            expect_field(data, "lines", &initial["lines"])?;
            expect_field(data, "terms", &initial["terms"])?;
            expect_field(data, "working_copy_version", &initial["working_copy_version"])?;
            expect_field(single(data, "lines")?, "sales_order_line_id", &json!(line))
        },
        "TC_1176" => {
            let now = change.draft()?;
            expect_field(data, "version", &now["version"])?;
            expect_field(data, "working_copy_version", &now["working_copy_version"])?;
            if copy_version(data)? <= stale_copy {
                return Err("working copy version did not advance".into());
            }
            let row = single(data, "lines")?;
            expect_field(row, "sales_order_line_id", &json!(line))?;
            expect_field(&row["goods"], "quantity", &json!("2"))?;
            expect_field(&now, "lines", &data["lines"])
        },
        "TC_1170" | "TC_1172" | "TC_1174" | "TC_1177" => {
            let field = if matches!(case.id.as_str(), "TC_1174" | "TC_1177") {
                "expected_version"
            } else {
                "version"
            };
            field_error(&result, field)?;
            check_stored(&after, &before)
        },
        "TC_2965" | "TC_2969" | "TC_2970" => {
            expect_field(&result, "code", &json!("CONFLICT"))?;
            check_stored(&after, &before)?;
            expect_field(&change.draft()?, "lines", &saved.ok_or("missing latest draft")?["lines"])
        },
        _ => Err(format!("unexpected sales change case {}", case.id).into()),
    }
}

pub(in crate::cases) fn approve_quantity_change(
    sales: &SalesFixture<'_>,
    sale: &Value,
    approver: &str,
    quantity: &str,
    key: &str,
) -> Result<Value> {
    let source = text(sale, "id")?;
    let line = text(single(sale, "lines")?, "id")?;
    let revision = array(sale, "revisions")?
        .iter()
        .find(|revision| revision["id"] == sale["current_revision_id"])
        .ok_or("effective sale did not include its current revision")?;
    let created = sales.base.request(
        "POST",
        CHANGES,
        Some(&json!({
            "sales_order_id":source,"change_type":"QUANTITY","expected_base_revision_no":revision["revision_no"],
            "reason":"按新的合同数量调整","idempotency_key":format!("{key}-create"),
        })),
    )?;
    let change = Change { sales, id: text(&created, "id")?, source, line, approver };
    change.save_quantity(quantity)?;
    check_submission(&change.submit(&format!("{key}-submit"))?)?;
    let result = change.decide("APPROVE", None, &format!("{key}-approve"), 200)?;
    expect_field(&result, "success", &json!(true))?;
    let effective = sales.order(source)?;
    if effective["current_revision_id"] == sale["current_revision_id"] {
        return Err("approved sales change did not create a new effective revision".into());
    }
    Ok(effective)
}

pub(in crate::cases) fn configure(sales: &SalesFixture<'_>) -> Result<String> {
    let (actor, token) = sales.base.provision(
        "it-sales-change-approver",
        &[
            "approval_instance:read",
            "approval_instance:decide",
            "sales_order:detail",
            "sales_change_order:detail",
            "work_item:list",
            "work_item:detail",
        ],
    )?;
    sales.base.publish_approval("sales_change_order", &actor)?;
    Ok(token)
}

struct Change<'a, 's> {
    sales: &'a SalesFixture<'s>,
    id: &'a str,
    source: &'a str,
    line: &'a str,
    approver: &'a str,
}

impl Change<'_, '_> {
    fn path(&self) -> String {
        format!("{CHANGES}/{}", self.id)
    }
    fn detail(&self) -> Result<Value> {
        self.sales.base.request("GET", &self.path(), None)
    }
    fn draft(&self) -> Result<Value> {
        self.sales.base.request("GET", &format!("{}/draft", self.path()), None)
    }

    fn save_quantity(&self, quantity: &str) -> Result<Value> {
        let draft = self.draft()?;
        let mut lines = draft["lines"].clone();
        lines[0]["goods"]["quantity"] = json!(quantity);
        self.sales.base.request("POST", &format!("{}/draft", self.path()), Some(&json!({
            "expected_version": draft["version"], "expected_working_copy_version": draft["working_copy_version"],
            "reason": "按新的合同数量调整", "lines": lines, "terms": draft["terms"],
        })))
    }

    fn submit(&self, key: &str) -> Result<Value> {
        let detail = self.detail()?;
        self.sales.base.request(
            "POST",
            &format!("{}/submit-impact", self.path()),
            Some(&json!({
                "version": detail["version"], "idempotency_key": key,
            })),
        )
    }

    fn approval_task(&self) -> Result<Value> {
        self.sales.base.drain_resource_grants()?;
        let page = data_request(
            self.sales.base.session,
            "GET",
            "/admin/work-items?scope=mine&work_item_type=DOCUMENT_APPROVAL&page=1&page_size=10",
            self.approver,
            None,
        )?;
        let row = single(&page, "items")?;
        text(row, "id")?;
        Ok(row.clone())
    }

    fn decide(&self, decision: &str, reason: Option<&str>, key: &str, status: u16) -> Result<Value> {
        let task = self.approval_task()?;
        request(
            self.sales.base.session,
            "POST",
            "/admin/approval-decisions",
            self.approver,
            Some(&json!({
                "work_item_id": task["id"], "expected_task_version": task["task_version"],
                "decision": decision, "reason": reason, "idempotency_key": key,
            })),
            status,
        )
    }

    fn documented(&self, case: &Case, stale: u64, stale_copy: u64, args: &[(&str, &str)]) -> Result<Value> {
        let current = self.detail()?;
        let now = version(&current)?.to_string();
        let latest_copy = if case.url.ends_with("/draft") && !case.payload.is_empty() {
            copy_version(&self.draft()?)?.to_string()
        } else {
            "1".to_owned()
        };
        let old = if case.id == "TC_2965" { stale_copy } else { stale }.to_string();
        let mut vars = args.to_vec();
        vars.extend([
            ("sales_change_order_id", self.id),
            ("sales_order_id", self.source),
            ("sales_order_line_id", self.line),
            ("sku_id", text(&self.sales.sku, "id")?),
            ("sku_revision_id", text(&self.sales.sku, "current_revision_id")?),
            ("unit_code", UNIT_CODE),
            ("idempotency_key", "it-review-csv-command"),
            ("record_version", now.as_str()),
            ("expected_version", now.as_str()),
            ("expected_working_copy_version", latest_copy.as_str()),
            ("stale_version", old.as_str()),
        ]);
        let url = bind_template(&case.url, &vars)?;
        let payload = if case.payload.is_empty() {
            None
        } else {
            let mut body: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
            for field in
                ["version", "expected_version", "expected_working_copy_version", "expected_base_revision_no"]
            {
                if let Some(value) = body[field].as_str() {
                    body[field] = json!(value.parse::<u64>()?);
                }
            }
            Some(body)
        };
        request(
            self.sales.base.session,
            &case.method,
            &url,
            &self.sales.base.token,
            payload.as_ref(),
            case.expected_status,
        )
    }
}

fn copy_version(draft: &Value) -> Result<u64> {
    draft["working_copy_version"]
        .as_u64()
        .filter(|version| *version > 0)
        .ok_or_else(|| "no working copy version in sales change draft".into())
}

fn list_for_sale(sales: &SalesFixture<'_>, sale: &str) -> Result<Value> {
    sales.base.request("GET", &format!("{CHANGES}?sales_order_id={sale}&page=1&page_size=10"), None)
}

fn check_submission(data: &Value) -> Result<()> {
    expect_field(data, "status", &json!("IN_APPROVAL"))?;
    text(data, "current_submission_id")?;
    text(&data["approval"]["instance"], "id")?;
    expect_field(&data["approval"]["instance"], "status", &json!("RUNNING"))
}

fn check_stored(after: &Value, original: &Value) -> Result<()> {
    for field in ["id", "sales_order_id", "status", "version", "base_revision_id", "current_submission_id"] {
        expect_field(after, field, &original[field])?;
    }
    Ok(())
}

pub(super) fn floor(case: &Case, session: &TestSession) -> Result<()> {
    use crate::cases::finance::physical_purchase::PhysicalSourcing;

    let sales = SalesFixture::new(session)?;
    let source = sales.create_effective("IT-SALES-CHANGE-DELIVERY-FLOOR", 10)?;
    let sale_id = text(&source, "id")?;
    let sourcing = PhysicalSourcing::for_sale(&sales, &source)?;
    let purchase = sourcing.pending_with_quantity("it-sales-change-physical-sourcing", 10)?;
    let purchase_decision = purchase.approve(&purchase.decision("it-sales-change-purchase-approve")?)?;
    expect_field(&purchase_decision, "instance_status", &json!("APPROVED"))?;
    let effective = purchase.recent_order()?;
    expect_field(&effective, "status", &json!("EFFECTIVE"))?;
    let original_purchase_line = single(&effective, "lines")?;
    expect_field(original_purchase_line, "quantity", &json!("10"))?;
    expect_field(original_purchase_line, "sales_order_line_id", &json!(sourcing.sale_line_id))?;
    let delivery = PurchasedDelivery {
        sales: &sales,
        sale_id,
        purchase_id: &purchase.purchase_id,
        purchase_line: text(original_purchase_line, "line_id")?,
        warehouse: &sourcing.warehouse_id,
    };
    let receivable = receivable_proof(&sales, sale_id)?;
    delivery.post("5", "it-review-floor-delivery-one")?;
    check_delivered(&sales, sale_id, "5")?;
    let approver = configure(&sales)?;
    let create = documented_case("sales_review", "TC_1166")?;
    let before = documented_request(
        session,
        &create,
        &sales.base.token,
        &[("sales_order_id", sale_id), ("idempotency_key", CASE_KEY)],
    )?;
    let id = text(&before["data"], "id")?;
    let change =
        Change { sales: &sales, id, source: sale_id, line: &sourcing.sale_line_id, approver: &approver };
    if case.id == "TC_2968" {
        delivery.post("1", "it-review-floor-delivery-two")?;
        check_delivered(&sales, sale_id, "6")?;
        let saved = change.save_quantity("6")?;
        expect_field(&single(&saved, "lines")?["goods"], "quantity", &json!("6"))?;
        let response = change.documented(case, 1, 1, &[])?;
        let submitted = &response["data"];
        check_submission(submitted)?;
        let instance = text(&submitted["approval"]["instance"], "id")?;
        let materials = data_request(
            session,
            "GET",
            &format!("/admin/approval-instances/{instance}/materials"),
            &approver,
            None,
        )?;
        let detail = materials.to_string();
        if !detail.contains("数量 10 ITCOM → 6 ITCOM") {
            return Err(
                format!("change approval materials did not preserve frozen quantity 6: {materials}").into()
            );
        }
        if !detail.contains(&purchase.purchase_id) || !detail.contains(&sourcing.sale_line_id) {
            return Err(
                format!("change approval materials omitted affected purchase and line: {materials}").into()
            );
        }
        check_stored(&change.detail()?, submitted)?;
    } else {
        let saved = change.save_quantity("5")?;
        expect_field(&single(&saved, "lines")?["goods"], "quantity", &json!("5"))?;
        let submitted = if case.id == "TC_3450" {
            let ready = change.submit("it-sales-change-before-additional-delivery")?;
            check_submission(&ready)?;
            Some(ready)
        } else {
            None
        };
        delivery.post("1", "it-review-floor-delivery-two")?;
        check_delivered(&sales, sale_id, "6")?;
        let current = change.detail()?;
        if let Some(submitted) = submitted {
            let task = change.approval_task()?;
            let response = documented_request(
                session,
                case,
                &approver,
                &[
                    ("approval_work_item_id", text(&task, "id")?),
                    ("task_version", text(&task, "task_version")?),
                    ("request_key", "it-sales-change-approve-after-additional-delivery"),
                ],
            )?;
            expect_field(&response, "code", &json!("BUSINESS_RULE_BLOCKED"))?;
            expect_field(&change.approval_task()?, "id", &task["id"])?;
            check_stored(&change.detail()?, &submitted)?;
        } else {
            let response = change.documented(case, 1, 1, &[])?;
            expect_field(&response, "code", &json!("BUSINESS_RULE_BLOCKED"))?;
            let message = text(&response, "errorMessage")?;
            if !message.contains("履约") || !message.contains('6') {
                return Err(format!(
                    "quantity floor rejection did not identify the six delivered units: {message}"
                )
                .into());
            }
            check_stored(&change.detail()?, &current)?;
        }
    }
    expect_field(&sales.order(sale_id)?, "current_revision_id", &source["current_revision_id"])?;
    if receivable_proof(&sales, sale_id)? != receivable {
        return Err(
            "pending or rejected quantity change modified original receivable amounts or entries".into()
        );
    }
    check_delivered(&sales, sale_id, "6")
}

fn receivable_proof(sales: &SalesFixture<'_>, id: &str) -> Result<Value> {
    let rows = sales.base.request("GET", &format!("/admin/receivable-accounts?sales_order_id={id}"), None)?;
    let account = text(single(&rows, "items")?, "id")?;
    let stored = sales.base.request("GET", &format!("/admin/receivable-accounts/{account}"), None)?;
    Ok(
        json!({"entries":stored["entries"],"gross_total":stored["gross_total"],"open_total":stored["open_total"]}),
    )
}

struct PurchasedDelivery<'a, 's> {
    sales: &'a SalesFixture<'s>,
    sale_id: &'a str,
    purchase_id: &'a str,
    purchase_line: &'a str,
    warehouse: &'a str,
}

impl PurchasedDelivery<'_, '_> {
    fn post(&self, quantity: &str, idempotency: &str) -> Result<()> {
        let base = &self.sales.base;
        let receipt = base.request(
            "POST",
            "/admin/purchase-receipts",
            Some(&json!({
                "receipt_no":idempotency,"purchase_order_id":self.purchase_id,"warehouse_id":self.warehouse,
                "lines":[{"purchase_order_revision_line_id":self.purchase_line,"received_quantity":quantity,
                    "qualified_quantity":quantity,"rejected_quantity":"0"}],
            })),
        )?;
        let id = text(&receipt, "id")?;
        let posted = base.request(
            "POST",
            &format!("/admin/purchase-receipts/{id}/post"),
            Some(&json!({
                "version":receipt["version"],
            })),
        )?;
        expect_field(&posted, "status", &json!("POSTED"))?;

        let page = base.request(
            "GET",
            &format!("/admin/deliveries?sales_order_id={}&status=DRAFT", self.sale_id),
            None,
        )?;
        let draft = single(&page, "items")?;
        let delivery = format!("/admin/deliveries/{}", text(draft, "id")?);
        let arrangement_path = format!("{delivery}/delivery-arrangements");
        let arrangement = base.request("GET", &arrangement_path, None)?;
        let line = single(&arrangement, "lines")?;
        base.request("PUT", &arrangement_path, Some(&json!({
            "expected_version":arrangement["version"],"reason":"变更审核原单实物交付夹具","reset_packages":false,
            "lines":[{"line_id":line["line_id"],"allocations":[{"recipient":"测试收货人","phone":"13800000000",
                "region_code":"440305","address":"测试路1号","quantity":quantity}]}],
        })))?;
        let updated = base.request("GET", &delivery, None)?;
        let address = &updated["address_snapshot"];
        let key = text(single(address, "destinations")?, "key")?;
        let line = text(single(&updated, "lines")?, "id")?;
        let packed = json!([{"delivery_line_id":line,"quantity":quantity}]);
        base.request("PUT", &delivery, Some(&json!({
            "version":updated["delivery"]["version"],"packing":{"source_version":address["source_version"],
                "dispatch":[{"destination_key":key,"items":packed}],"packages":[{"id":"box-1","destination_key":key,
                    "carrier":"测试承运商","tracking_no":idempotency,"items":packed}]},
        })))?;
        let packed = base.request("GET", &delivery, None)?;
        let result = base.request(
            "POST",
            &format!("{delivery}/post"),
            Some(&json!({"version":packed["delivery"]["version"]})),
        )?;
        expect_field(&result, "status", &json!("SHIPPED"))
    }
}

fn check_delivered(sales: &SalesFixture<'_>, sale_id: &str, delivered: &str) -> Result<()> {
    let values = sales.base.request(
        "GET",
        &format!("/admin/customer-acceptances/eligible?sales_order_id={sale_id}"),
        None,
    )?;
    let row = single(&values, "sales_lines")?;
    let total = array(row, "fulfillment_facts")?.iter().try_fold(0_u64, |sum, fact| -> Result<u64> {
        let quantity = text(fact, "eligible_quantity")?;
        let (units, fraction) = quantity.split_once('.').unwrap_or((quantity, ""));
        if fraction.bytes().any(|digit| digit != b'0') {
            return Err(format!("unexpected fractional delivery quantity {quantity}").into());
        }
        Ok(sum + units.parse::<u64>()?)
    })?;
    if total.to_string() != delivered {
        return Err(format!("expected {delivered} actual delivered units, got {total}").into());
    }
    Ok(())
}
