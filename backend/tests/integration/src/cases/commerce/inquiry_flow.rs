use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, bind_template, expect_field};

use super::fixtures::{CUSTOMER_NAME, CommerceFixture, PRODUCT_NAME, SKU_CODE, UNIT_CODE};
use super::selection_flow::{field_error, rejection, single};
use super::{array, data_request, documented_case, documented_request, request, text, version};

const SALES: &str = "/admin/sales-inquiries";
const PROCUREMENT: &str = "/admin/procurement-inquiries";
const LINE: &str = "it-inquiry-line";
const PRICE: &str = "it-inquiry-supply-price";
const FEE: &str = "it-inquiry-delivery-fee";
const PUBLISH_KEY: &str = "it-publish-inquiry-feedback";
const WORKBOOK_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_1072" {
        let base = CommerceFixture::new(session)?;
        let result = documented_request(session, case, &base.token, &[("customer_id", &base.customer_id)])?;
        return rejection(&result, "QUERY_INVALID", "查询条件");
    }
    let base = CommerceFixture::new(session)?;
    let sku = base.product()?;
    let sku_id = text(&sku, "id")?;
    if case.id == "TC_1077" {
        let vars = creation_variables(&base, &sku, "it-missing-inquiry-create-key")?;
        let response = documented_request(session, case, &base.token, &vars)?;
        field_error(&response, "command_key")?;
        let page = base.request("GET", &format!("{SALES}?customer_id={}", base.customer_id), None)?;
        return expect_field(&page, "total", &json!(0));
    }
    let flow = Inquiry::create(&base, &sku, "it-flow-inquiry-create", None)?;
    if matches!(case.id.as_str(), "TC_1079" | "TC_1081" | "TC_1087" | "TC_1106" | "TC_2873" | "TC_2880") {
        return draft_case(case, &flow);
    }
    if matches!(case.id.as_str(), "TC_1089" | "TC_1094" | "TC_2891" | "TC_2892" | "TC_2893") {
        return bad_workbook(case, &flow);
    }
    flow.rule(&base.account)?;
    let task = flow.submit()?;
    if matches!(
        case.id.as_str(),
        "TC_1070" | "TC_1099" | "TC_1110" | "TC_1112" | "TC_1126" | "TC_1130" | "TC_2874"
    ) {
        return query_case(case, &flow, &task);
    }
    if matches!(
        case.id.as_str(),
        "TC_1123"
            | "TC_1124"
            | "TC_1125"
            | "TC_1127"
            | "TC_1128"
            | "TC_2883"
            | "TC_2884"
            | "TC_2885"
            | "TC_2886"
    ) {
        return quote_case(case, &flow, &task, sku_id);
    }
    if matches!(case.id.as_str(), "TC_1069" | "TC_1129" | "TC_1131" | "TC_1132") {
        return fee_basis_case(case, &flow, &task);
    }
    feedback_case(case, &flow, &task, &sku)
}

fn creation_variables<'a>(
    base: &'a CommerceFixture<'_>,
    sku: &'a Value,
    key: &'a str,
) -> Result<[(&'static str, &'a str); 11]> {
    Ok([
        ("customer_id", &base.customer_id),
        ("customer_name", CUSTOMER_NAME),
        ("sales_owner_user_id", &base.account),
        ("business_org_unit_id", &base.org_id),
        ("line_id", LINE),
        ("sku_id", text(sku, "id")?),
        ("sku_revision_id", text(sku, "current_revision_id")?),
        ("sku_no", SKU_CODE),
        ("product_name", PRODUCT_NAME),
        ("unit_code", UNIT_CODE),
        ("command_key", key),
    ])
}

struct Inquiry<'a, 's> {
    base: &'a CommerceFixture<'s>,
    id: String,
}

impl<'a, 's> Inquiry<'a, 's> {
    fn create(base: &'a CommerceFixture<'s>, sku: &Value, key: &str, deadline: Option<u64>) -> Result<Self> {
        let template = documented_case("sales_inquiry", "TC_1076")?;
        let vars = creation_variables(base, sku, key)?;
        let mut body: Value = serde_json::from_str(&bind_template(&template.payload, &vars)?)?;
        if let Some(deadline) = deadline {
            body["data"]["deadline_at"] = json!(deadline);
        }
        let created = base.request("POST", SALES, Some(&body))?;
        expect_field(&created, "status", &json!("draft"))?;
        Ok(Self { base, id: text(&created, "inquiry_id")?.to_owned() })
    }

    fn sales(&self) -> String {
        format!("{SALES}/{}", self.id)
    }
    fn procurement(&self) -> String {
        format!("{PROCUREMENT}/{}", self.id)
    }

    fn current(&self) -> Result<Value> {
        self.base.request("GET", &self.sales(), None)
    }

    fn buyer(&self, task: &str, token: &str) -> Result<Value> {
        data_request(self.base.session, "GET", &format!("{}?task_id={task}", self.procurement()), token, None)
    }

    fn rule(&self, owner: &str) -> Result<()> {
        self.base.request("POST", "/admin/procurement-responsibility-rules", Some(&json!({
            "rule_type": "INQUIRY", "owner_user_ids": [owner], "strategy": "ROUND_ROBIN", "status": "active",
        })))?;
        Ok(())
    }

    fn submit(&self) -> Result<String> {
        let result = self.base.request("POST", &format!("{}/submit", self.sales()), Some(&json!({
            "command_key": format!("it-inquiry-submit-{}", self.id), "expected_version": version(&self.current()?)?, "reason": "提交询价需求",
        })))?;
        expect_field(&result, "status", &json!("procurement_processing"))?;
        let [task] = array(&result, "task_ids")? else {
            return Err(format!("expected one task, got {result}").into());
        };
        task.as_str().map(str::to_owned).ok_or_else(|| "non-string inquiry task ID".into())
    }

    fn task_command(&self, task: &str, key: &str) -> Result<Value> {
        let buyer = self.buyer(task, &self.base.token)?;
        let work = single(&buyer, "work_items")?;
        expect_field(work, "id", &json!(task))?;
        Ok(
            json!({"command_key": key, "expected_version": version(&buyer)?, "task_id": task, "task_version": version(work)?}),
        )
    }

    fn save_feedback(&self, task: &str, fee: bool) -> Result<Value> {
        let mut body = self.task_command(task, "it-save-inquiry-feedback")?;
        body["data"] = feedback(fee);
        self.base.request("PUT", &format!("{}/feedback", self.procurement()), Some(&body))
    }

    fn publish(&self, task: &str) -> Result<Value> {
        let body = self.task_command(task, PUBLISH_KEY)?;
        let published = self.base.request("POST", &format!("{}/publish", self.procurement()), Some(&body))?;
        expect_field(&published, "status", &json!("awaiting_sales"))?;
        Ok(published)
    }

    fn accept(&self) -> Result<Value> {
        let sales = self.current()?;
        let accepted = self.base.request("POST", &format!("{}/accept", self.sales()), Some(&json!({
            "command_key":"it-flow-accept-feedback", "expected_version": version(&sales)?, "feedback_round": sales["feedback_round"],
        })))?;
        expect_field(&accepted, "status", &json!("confirmed"))?;
        Ok(accepted)
    }

    fn documented(
        &self,
        case: &Case,
        task: Option<&str>,
        extras: &[(&str, &str)],
        token: Option<&str>,
    ) -> Result<Value> {
        let current = self.current()?;
        let expected = version(&current)?.to_string();
        let round = if current["feedback_round"] == 0 {
            "1".to_owned()
        } else {
            current["feedback_round"].to_string()
        };
        let task_version = task
            .map(|id| {
                self.buyer(id, &self.base.token).and_then(|buyer| version(single(&buyer, "work_items")?))
            })
            .transpose()?
            .unwrap_or(1)
            .to_string();
        let mut vars = extras.to_vec();
        vars.extend([
            ("inquiry_id", self.id.as_str()),
            ("command_key", "it-inquiry-api-case"),
            ("expected_version", expected.as_str()),
            ("work_item_version", task_version.as_str()),
            ("task_id", task.unwrap_or(ABSENT_FIXTURE_ID)),
            ("line_id", LINE),
            ("inquiry_price_id", PRICE),
            ("fee_id", FEE),
            ("inquiry_fee_id", FEE),
            ("feedback_round", round.as_str()),
            ("payment_term_code", "PERIOD_MONTH_15"),
            ("stale_requirement_version", "2"),
        ]);
        let path = bind_template(&case.url, &vars)?;
        let payload = if case.payload.is_empty() {
            None
        } else {
            let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
            for number in ["expected_version", "task_version", "feedback_round", "requirement_version"] {
                if let Some(field) = payload.get_mut(number)
                    && let Some(raw) = field.as_str()
                {
                    *field = json!(raw.parse::<u64>()?);
                }
            }
            Some(payload)
        };
        request(
            self.base.session,
            &case.method,
            &path,
            token.unwrap_or(&self.base.token),
            payload.as_ref(),
            case.expected_status,
        )
    }
}

fn feedback(with_fee: bool) -> Value {
    let mut data = json!({"lines": [{
        "line_id": LINE, "conclusion": "available", "available_quantity": "1.00",
        "prices": [{"price_id": PRICE, "unit_price_gross": "12.00", "tax_rate": "0.13"}],
    }]});
    if with_fee {
        data["fees"] =
            json!([{"fee_id": FEE, "name":"配送", "amount_gross":"5.00", "tax_rate":"0", "line_ids":[LINE]}]);
    }
    data
}

fn unchanged(flow: &Inquiry<'_, '_>, before: &Value) -> Result<()> {
    let after = flow.current()?;
    for field in ["id", "version", "status", "draft", "requirements", "feedbacks", "fee_allocations"] {
        expect_field(&after, field, &before[field])?;
    }
    Ok(())
}

fn draft_case(case: &Case, flow: &Inquiry<'_, '_>) -> Result<()> {
    let before = flow.current()?;
    if case.id == "TC_2873" {
        let (_, token) = flow.base.provision("it-inquiry-other-sales", &["sales_inquiry:detail"])?;
        let result = flow.documented(case, None, &[], Some(&token))?;
        expect_field(&result, "code", &json!("NOT_FOUND"))?;
        return expect_field(&result, "data", &Value::Null);
    }
    if case.id == "TC_2880" {
        let (buyer, _) = buyer_user(flow.base, "it-inquiry-suspended-buyer")?;
        flow.rule(&buyer)?;
        flow.base.request("PUT", &format!("/admin/admins/{buyer}"), Some(&json!({"status":"suspended"})))?;
    }
    let result = if case.id == "TC_1079" {
        let path = bind_template(&case.url, &[("inquiry_id", &flow.id)])?;
        request(
            flow.base.session,
            &case.method,
            &path,
            &flow.base.token,
            Some(&json!({
                "expected_version": version(&before)?, "data": before["draft"],
            })),
            case.expected_status,
        )?
    } else {
        flow.documented(case, None, &[], None)?
    };
    match case.id.as_str() {
        "TC_1106" => rejection(&result, "QUERY_INVALID", "查询条件")?,
        "TC_2880" => {
            expect_field(&result, "code", &json!("INVALID_REQUEST"))?;
            let queue = flow.base.request("GET", PROCUREMENT, None)?;
            expect_field(&queue, "total", &json!(0))?;
        },
        _ => field_error(&result, "command_key")?,
    }
    unchanged(flow, &before)
}

fn query_case(case: &Case, flow: &Inquiry<'_, '_>, task: &str) -> Result<()> {
    if case.id == "TC_2874" {
        let (_, token) = buyer_user(flow.base, "it-inquiry-unrelated-buyer")?;
        let result = flow.documented(case, Some(task), &[], Some(&token))?;
        expect_field(&result, "code", &json!("NOT_FOUND"))?;
        return expect_field(&result, "data", &Value::Null);
    }
    let result = flow.documented(
        case,
        Some(task),
        &[("inquiry_fee_basis_id", ABSENT_FIXTURE_ID), ("inquiry_fee_evidence_asset_id", ABSENT_FIXTURE_ID)],
        None,
    )?;
    rejection(&result, "QUERY_INVALID", "查询条件")
}

fn feedback_case(case: &Case, flow: &Inquiry<'_, '_>, task: &str, sku: &Value) -> Result<()> {
    let id = case.id.as_str();
    let published = matches!(
        id,
        "TC_1082"
            | "TC_1083"
            | "TC_1084"
            | "TC_1085"
            | "TC_1098"
            | "TC_1100"
            | "TC_1102"
            | "TC_1111"
            | "TC_1117"
            | "TC_1118"
            | "TC_2871"
            | "TC_2882"
    );
    if published || matches!(id, "TC_1121" | "TC_1122") {
        flow.save_feedback(task, matches!(id, "TC_1100" | "TC_1102"))?;
        if published {
            flow.publish(task)?;
        }
    }
    if matches!(id, "TC_1098" | "TC_1100" | "TC_1102") {
        flow.accept()?;
    }
    let before = flow.current()?;
    let target = if matches!(id, "TC_1115" | "TC_1116") {
        Some(buyer_user(flow.base, "it-inquiry-recipient")?)
    } else {
        None
    };
    if id == "TC_2871" {
        Inquiry::create(flow.base, sku, "it-second-inquiry-open-task", None)?.submit()?;
    }
    let mut extras = vec![("sales_order_id", ABSENT_FIXTURE_ID)];
    if let Some((ref user, _)) = target {
        extras.push(("owner_user_id", user));
    }
    if id == "TC_1111" {
        extras.push(("command_key", PUBLISH_KEY));
    }
    let result = flow.documented(case, Some(task), &extras, None)?;
    if case.expected_status >= 400 {
        let field = match id {
            "TC_1102" => "expected_version",
            "TC_2888" => "data.fees[0].amount_gross",
            "TC_2889" => "data.lines[0].prices[0].unit_price_gross",
            _ => "command_key",
        };
        field_error(&result, field)?;
        return unchanged(flow, &before);
    }
    let data = &result["data"];
    match id {
        "TC_1119" | "TC_2887" => {
            expect_field(data, "status", &json!("procurement_processing"))?;
            let buyer = flow.buyer(task, &flow.base.token)?;
            let feedback = single(&buyer, "feedback_work")?;
            expect_field(feedback, "actor_id", &json!(flow.base.account))?;
            expect_field(feedback, "frozen", &json!(false))?;
            let price = single(single(&feedback["data"], "lines")?, "prices")?;
            expect_field(price, "price_id", &json!(PRICE))?;
            if id == "TC_2887" {
                expect_field(price, "unit_price_gross", &Value::Null)?;
                expect_field(price, "tax_rate", &Value::Null)?;
            } else {
                expect_field(price, "unit_price_gross", &json!("12.00"))?;
            }
            let sales = flow.current()?;
            expect_field(&sales, "feedbacks", &json!([]))?;
            if sales.get("feedback_work").is_some() {
                return Err("sales API disclosed unpublished feedback".into());
            }
            expect_field(&sales, "version", &data["version"])
        },
        "TC_1121" => {
            expect_field(data, "status", &json!("awaiting_sales"))?;
            let sales = flow.current()?;
            expect_field(&sales, "version", &data["version"])?;
            let feedback = single(&sales, "feedbacks")?;
            expect_field(feedback, "round", &data["feedback_round"])?;
            expect_field(single(&feedback["data"], "lines")?, "line_id", &json!(LINE))
        },
        "TC_1082" => {
            expect_field(data, "status", &json!("confirmed"))?;
            let after = flow.current()?;
            expect_field(&after, "version", &data["version"])?;
            expect_field(single(&after, "acceptances")?, "feedback_round", &data["feedback_round"])
        },
        "TC_1084" | "TC_1117" | "TC_2882" => {
            expect_field(data, "status", &json!("procurement_processing"))?;
            let after = flow.current()?;
            expect_field(&after, "feedbacks", &before["feedbacks"])?;
            expect_field(&after, "version", &data["version"])?;
            let previous = flow.buyer(task, &flow.base.token)?;
            expect_field(single(&previous, "work_items")?, "status", &json!("COMPLETED"))?;
            let next = single(data, "task_ids")?.as_str().ok_or("missing renewed task ID")?;
            if next == task {
                return Err("renewal reused the completed task".into());
            }
            let next_task = flow.buyer(next, &flow.base.token)?;
            expect_field(single(&next_task, "work_items")?, "status", &json!("OPEN"))
        },
        "TC_1111" => {
            expect_field(data, "inquiry_id", &json!(flow.id))?;
            expect_field(data, "status", &json!("awaiting_sales"))?;
            expect_field(data, "feedback_round", &before["feedback_round"])?;
            for private in ["internal_quotes", "supplier_id", "fee_bases", "feedback_work"] {
                if data.get(private).is_some() {
                    return Err(format!("receipt disclosed {private}").into());
                }
            }
            unchanged(flow, &before)
        },
        "TC_1115" => {
            let (owner, token) = target.ok_or("missing reassignment recipient")?;
            let reassigned = flow.buyer(task, &token)?;
            expect_field(single(&reassigned, "work_items")?, "owner_user_id", &json!(owner))?;
            let current = flow.current()?;
            expect_field(&current, "version", &data["version"])?;
            expect_field(
                array(&current, "events")?.last().ok_or("reassignment event absent")?,
                "reason",
                &json!("集成测试业务变更"),
            )
        },
        "TC_1098" => {
            expect_field(data, "inquiry_id", &json!(flow.id))?;
            let line = single(data, "lines")?;
            expect_field(&line["requirement"], "line_id", &json!(LINE))?;
            expect_field(&line["requirement"], "sku_id", &sku["id"])?;
            expect_field(&line["price"], "price_id", &json!(PRICE))?;
            expect_field(&line["selection"], "quantity", &json!("1"))?;
            expect_field(
                single(&line["selection"], "allocations")?,
                "allocation_id",
                &json!("it-allocation-1"),
            )
        },
        "TC_1100" => {
            let sales = data.as_array().ok_or("fee sales data should be a list")?;
            if !sales.is_empty() {
                return Err(format!("unlinked inquiry should have no attributed sales, got {sales:?}").into());
            }
            let own = flow.current()?;
            expect_field(single(&own, "fee_statuses")?, "fee_id", &json!(FEE))
        },
        "TC_2871" => {
            expect_field(data, "total", &json!(1))?;
            let inquiry = single(data, "items")?;
            expect_field(inquiry, "id", &json!(flow.id))?;
            let work = single(inquiry, "work_items")?;
            expect_field(work, "id", &json!(task))?;
            expect_field(work, "owner_user_id", &json!(flow.base.account))?;
            expect_field(work, "status", &json!("COMPLETED"))
        },
        _ => Err(format!("unhandled feedback case {id}").into()),
    }
}

pub(in crate::cases) fn buyer_user(base: &CommerceFixture<'_>, login: &str) -> Result<(String, String)> {
    let (user, token) = base.provision(
        login,
        &[
            "procurement_inquiry:detail",
            "procurement_inquiry:list",
            "procurement_inquiry:publish",
            "procurement_inquiry:save_feedback",
            "purchase_order:create",
            "work_item:list",
            "work_item:detail",
        ],
    )?;
    let org = base.request("GET", "/admin/org-units", None)?;
    base.request("POST", "/admin/org-units/change", Some(&json!({
        "expected_version": org["version"], "idempotency_key": format!("it-inquiry-transfer-{login}"),
        "reason":"采购询价责任测试组织", "change":{"operation":"transfer_member", "user_id":user, "org_unit_id":base.org_id},
    })))?;
    Ok((user, token))
}

fn offering(flow: &Inquiry<'_, '_>, sku_id: &str) -> Result<(String, String)> {
    let list = flow.base.request(
        "GET",
        "/admin/supplier-offerings?page=1&page_size=10&availability_status=AVAILABLE",
        None,
    )?;
    let offer = array(&list, "items")?
        .iter()
        .find(|item| item["sku_id"] == sku_id)
        .ok_or("active supplier offering for inquiry SKU not found")?;
    Ok((text(offer, "supplier_id")?.to_owned(), text(offer, "id")?.to_owned()))
}

fn quote_case(case: &Case, flow: &Inquiry<'_, '_>, task: &str, sku_id: &str) -> Result<()> {
    let (supplier, offer) = offering(flow, sku_id)?;
    let before = flow.current()?;
    let vars =
        [("sku_id", sku_id), ("supplier_id", supplier.as_str()), ("supplier_offering_id", offer.as_str())];
    let path = format!("{}/internal-quotes?task_id={task}", flow.procurement());
    if case.id == "TC_1125" {
        let save = documented_case("sales_inquiry", "TC_1127")?;
        flow.documented(&save, Some(task), &vars, None)?;
    }
    let result = flow.documented(case, Some(task), &vars, None)?;
    if case.expected_status < 400 {
        let quotes = flow.base.request("GET", &path, None)?;
        let [quote] = quotes.as_array().ok_or("inquiry quotes should be an array")?.as_slice() else {
            return Err(format!("expected only the current task's quote, got {quotes}").into());
        };
        expect_field(quote, "supplier_id", &json!(supplier))?;
        expect_field(quote, "supplier_offering_id", &json!(offer))?;
        expect_field(quote, "line_id", &json!(LINE))?;
        expect_field(&quote["terms"], "unit_cost_gross", &json!("1.00"))?;
        if case.id == "TC_1125" {
            expect_field(&result, "data", &quotes)?;
        }
        return Ok(());
    }
    match case.id.as_str() {
        "TC_2883" => field_error(&result, "quote.terms.unit_cost_gross")?,
        "TC_2884" => field_error(&result, "rows[0].quote.terms.freight_gross")?,
        "TC_2885" => expect_field(&result, "code", &json!("CONFLICT"))?,
        "TC_2886" => rejection(&result, "INVALID_REQUEST", "重复")?,
        _ => field_error(&result, "command_key")?,
    }
    let quotes = flow.base.request("GET", &path, None)?;
    if quotes != json!([]) {
        return Err(format!("rejected quote wrote records: {quotes}").into());
    }
    unchanged(flow, &before)
}

fn fee_basis_case(case: &Case, flow: &Inquiry<'_, '_>, task: &str) -> Result<()> {
    use super::fixtures::PDF;
    flow.save_feedback(task, true)?;
    let offers = flow.base.request(
        "GET",
        "/admin/supplier-offerings?page=1&page_size=10&availability_status=AVAILABLE",
        None,
    )?;
    let supplier = text(single(&offers, "items")?, "supplier_id")?;
    let asset = flow.base.upload_pdf("inquiry-fee-basis.pdf")?;
    let vars = [("payee_supplier_id", supplier), ("attachment_id", asset.as_str())];
    let before = flow.current()?;
    if matches!(case.id.as_str(), "TC_1069" | "TC_1129") {
        let save = documented_case("sales_inquiry", "TC_1131")?;
        flow.documented(&save, Some(task), &vars, None)?;
    }
    let fee_path = format!("{}/fee-bases?task_id={task}&feedback_round=1", flow.procurement());
    let bases = if case.id == "TC_1131" {
        flow.documented(case, Some(task), &vars, None)?;
        flow.base.request("GET", &fee_path, None)?
    } else if case.id == "TC_1129" {
        flow.documented(case, Some(task), &vars, None)?["data"].clone()
    } else if case.id == "TC_1132" {
        let result = flow.documented(case, Some(task), &vars, None)?;
        field_error(&result, "command_key")?;
        let listed = flow.base.request("GET", &fee_path, None)?;
        if listed != json!([]) {
            return Err(format!("invalid fee basis request wrote {listed}").into());
        }
        return unchanged(flow, &before);
    } else {
        flow.base.request("GET", &fee_path, None)?
    };
    let [basis] = bases.as_array().ok_or("fee bases should be an array")?.as_slice() else {
        return Err(format!("expected one fee basis, got {bases}").into());
    };
    expect_field(basis, "fee_id", &json!(FEE))?;
    expect_field(basis, "payee_supplier_id", &json!(supplier))?;
    expect_field(basis, "attachment_ids", &json!([asset]))?;
    if case.id == "TC_1069" {
        let path = bind_template(
            &case.url,
            &[
                ("inquiry_id", &flow.id),
                ("task_id", task),
                ("feedback_round", "1"),
                ("inquiry_fee_basis_id", text(basis, "id")?),
                ("inquiry_fee_evidence_asset_id", &asset),
            ],
        )?;
        let bearer = format!("Bearer {}", flow.base.token);
        let download = flow.base.session.send("GET", &path, &[("authorization", &bearer)], None)?;
        download.expect_status("GET", &path, 200)?;
        if download.body != PDF
            || download.headers.get("content-type").and_then(|value| value.to_str().ok())
                != Some("application/pdf")
        {
            return Err("fee-basis attachment differs from uploaded PDF".into());
        }
    }
    Ok(())
}

fn bad_workbook(case: &Case, flow: &Inquiry<'_, '_>) -> Result<()> {
    use super::fixtures::Multipart;
    let mut form = Multipart::default();
    let before = flow.current()?;
    let current_version = version(&before)?.to_string();
    match case.id.as_str() {
        "TC_1089" => form.text("customer_id", &flow.base.customer_id),
        "TC_1094" => form.text("expected_version", &current_version),
        "TC_2893" => {
            form.text("customer_id", &flow.base.customer_id);
            form.file("file", "选品明细.csv", WORKBOOK_MIME, b"PK\x03\x04");
        },
        _ => form.file("file", "inquiry_workbook.xlsx", WORKBOOK_MIME, b"PK\x03\x04"),
    }
    let path = bind_template(&case.url, &[("inquiry_id", &flow.id)])?;
    let response = form.send(flow.base.session, "POST", &path, &flow.base.token)?;
    response.expect_status("POST", &path, case.expected_status)?;
    let fragment = match case.id.as_str() {
        "TC_2891" => "询价版本",
        "TC_2892" => "客户",
        "TC_2893" => "xlsx",
        _ => "工作簿",
    };
    rejection(&response.json()?, "INVALID_REQUEST", fragment)?;
    unchanged(flow, &before)
}

pub(super) fn workbook(case: &Case, session: &TestSession) -> Result<()> {
    use super::fixtures::Multipart;
    let base = CommerceFixture::new(session)?;
    let sku = base.product()?;
    let existing = if matches!(case.id.as_str(), "TC_1093" | "TC_1095" | "TC_1096") {
        Some(Inquiry::create(&base, &sku, "it-workbook-base-draft", None)?)
    } else {
        None
    };
    let before = existing.as_ref().map(Inquiry::current).transpose()?;
    let mut form = Multipart::default();
    let preview_path = if let (Some(flow), Some(before)) = (&existing, &before) {
        form.text("expected_version", &version(before)?.to_string());
        format!("{}/imports/preview", flow.sales())
    } else {
        form.text("customer_id", &base.customer_id);
        format!("{SALES}/imports/preview")
    };
    form.file("file", "inquiry_workbook.xlsx", WORKBOOK_MIME, &inquiry_workbook()?);
    let response = form.send(session, "POST", &preview_path, &base.token)?;
    response.expect_status("POST", &preview_path, 200)?;
    let response = response.json()?;
    expect_field(&response, "success", &json!(true))?;
    let preview = &response["data"];
    let preview_id = text(preview, "preview_id")?;
    let fingerprint = text(preview, "input_fingerprint")?;
    expect_field(preview, "template_version", &json!("sales-inquiry-v2"))?;
    expect_field(preview, "errors", &json!([]))?;
    expect_field(preview, "merges", &json!([]))?;
    let line = single(&preview["data"], "lines")?;
    expect_field(line, "sku_id", &sku["id"])?;
    expect_field(line, "quantity", &json!("2"))?;
    expect_field(single(line, "allocations")?, "recipient", &json!("测试收货人"))?;
    if let (Some(flow), Some(before)) = (&existing, &before) {
        expect_field(preview, "expected_version", &before["version"])?;
        unchanged(flow, before)?;
    } else {
        expect_inquiry_count(&base, 0)?;
    }
    if matches!(case.id.as_str(), "TC_1088" | "TC_1093") {
        return Ok(());
    }

    let expected = before.as_ref().map(version).transpose()?.unwrap_or(1);
    let expected_text = expected.to_string();
    let vars = [
        ("inquiry_id", existing.as_ref().map_or(ABSENT_FIXTURE_ID, |flow| flow.id.as_str())),
        ("expected_version", expected_text.as_str()),
        ("command_key", "it-inquiry-import-workbook"),
        ("customer_id", base.customer_id.as_str()),
        ("preview_id", preview_id),
        ("preview_input_fingerprint", fingerprint),
    ];
    let path = bind_template(&case.url, &vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    if payload.get("expected_version").is_some() {
        payload["expected_version"] = json!(expected);
    }
    let first = if case.id == "TC_1091" {
        Some(request(session, &case.method, &path, &base.token, Some(&payload), 200)?)
    } else {
        None
    };
    let result = request(session, &case.method, &path, &base.token, Some(&payload), case.expected_status)?;
    if case.expected_status >= 400 {
        field_error(&result, "command_key")?;
        return match (existing, before) {
            (Some(flow), Some(before)) => unchanged(&flow, &before),
            _ => expect_inquiry_count(&base, 0),
        };
    }
    if let Some(first) = first {
        expect_field(&result, "data", &first["data"])?;
    }
    let data = &result["data"];
    expect_field(data, "preview_id", &json!(preview_id))?;
    expect_field(data, "line_count", &json!(1))?;
    expect_field(data, "allocation_count", &json!(1))?;
    let id = text(data, "inquiry_id")?;
    let stored = base.request("GET", &format!("{SALES}/{id}"), None)?;
    expect_field(&stored, "version", &data["version"])?;
    expect_field(&stored, "status", &json!("draft"))?;
    expect_field(single(&stored["draft"], "lines")?, "quantity", &json!("2"))?;
    expect_field(single(single(&stored["draft"], "lines")?, "allocations")?, "quantity", &json!("2"))?;
    if let Some(flow) = existing {
        expect_field(data, "inquiry_id", &json!(flow.id))?;
        if version(data)? <= expected {
            return Err("inquiry import did not advance the draft version".into());
        }
    }
    expect_inquiry_count(&base, 1)
}

fn expect_inquiry_count(base: &CommerceFixture<'_>, count: u64) -> Result<()> {
    let page = base.request("GET", &format!("{SALES}?customer_id={}", base.customer_id), None)?;
    expect_field(&page, "total", &json!(count))
}

// Generate the same versioned three-sheet XLSX structure accepted by the customer import parser.
pub fn inquiry_workbook() -> Result<Vec<u8>> {
    use std::io::{Cursor, Write};
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;
    let entries = [
        ("xl/workbook.xml", r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="商品清单" r:id="r1"/><sheet name="配送需求" r:id="r2"/><sheet name="填写说明" r:id="r3"/></sheets></workbook>"#.to_owned()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="r1" Target="worksheets/sheet1.xml"/><Relationship Id="r2" Target="worksheets/sheet2.xml"/><Relationship Id="r3" Target="worksheets/sheet3.xml"/></Relationships>"#.to_owned()),
        ("xl/worksheets/sheet1.xml", sheet(&[
            &["SKU编码", "商品名称", "规格", "单位", "需求数量", "销售价", "需求备注", "单位编码"],
            &[SKU_CODE, PRODUCT_NAME, "标准规格", "件", "2", "20.00", "询价工作簿导入", UNIT_CODE],
        ])),
        ("xl/worksheets/sheet2.xml", sheet(&[
            &["SKU编码", "收件人", "联系电话", "省", "市", "区县", "详细地址", "配送数量", "要求交付日期", "交付条件"],
            &[SKU_CODE, "测试收货人", "13800000000", "广东省", "深圳市", "南山区", "测试路1号", "2", "2027-03-01", "送达"],
        ])),
        ("xl/worksheets/sheet3.xml", sheet(&[&["模板版本", "sales-inquiry-v2"]])),
    ];
    let mut output = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, xml) in entries {
        output.start_file(name, SimpleFileOptions::default())?;
        output.write_all(xml.as_bytes())?;
    }
    Ok(output.finish()?.into_inner())
}

pub fn submitted_for_sku(
    base: &CommerceFixture<'_>,
    sku: &Value,
    buyer: &str,
) -> Result<(String, String, &'static str)> {
    let flow = Inquiry::create(base, sku, "it-submit-shared-inquiry", None)?;
    flow.rule(buyer)?;
    let task = flow.submit()?;
    Ok((flow.id, task, LINE))
}

fn sheet(rows: &[&[&str]]) -> String {
    use std::fmt::Write;
    let mut xml = "<worksheet><sheetData>".to_owned();
    for (row, cells) in rows.iter().enumerate() {
        for (column, value) in cells.iter().enumerate() {
            let coordinate = char::from(b'A' + column as u8);
            write!(xml, r#"<c r="{coordinate}{}" t="inlineStr"><is><t>{value}</t></is></c>"#, row + 1)
                .expect("write customer workbook XML into String");
        }
    }
    xml.push_str("</sheetData></worksheet>");
    xml
}

pub(super) fn sorted(case: &Case, session: &TestSession) -> Result<()> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let base = CommerceFixture::new(session)?;
    let sku = base.product()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let old = Inquiry::create(&base, &sku, "it-inquiry-earliest", Some(now - 7_200))?;
    let recent = Inquiry::create(&base, &sku, "it-inquiry-recent", Some(now - 3_600))?;
    let future = Inquiry::create(&base, &sku, "it-inquiry-future", Some(now + 3_600))?;
    Inquiry::create(&base, &sku, "it-inquiry-draft", Some(now - 10_800))?;
    old.rule(&base.account)?;
    for row in [&recent, &future, &old] {
        row.submit()?;
    }
    let result = documented_request(session, case, &base.token, &[])?;
    let data = &result["data"];
    expect_field(data, "total", &json!(2))?;
    let [first, second] = array(data, "items")? else {
        return Err("expected two overdue procurement inquiries".into());
    };
    for (row, fixture) in [(first, old), (second, recent)] {
        expect_field(row, "id", &json!(fixture.id))?;
        expect_field(row, "status", &json!("procurement_processing"))?;
    }
    Ok(())
}

pub(super) fn fee_conversion(case: &Case, session: &TestSession) -> Result<()> {
    use super::fixtures::{SALES_PATH, SalesFixture};
    let sales = SalesFixture::new(session)?;
    let (id, task, _) = submitted_for_sku(&sales.base, &sales.sku, &sales.base.account)?;
    let flow = Inquiry { base: &sales.base, id };
    flow.save_feedback(&task, true)?;
    let (supplier, _) = offering(&flow, text(&sales.sku, "id")?)?;
    let asset = sales.base.upload_pdf("inquiry-fee-source.pdf")?;
    let save = documented_case("sales_inquiry", "TC_1131")?;
    flow.documented(
        &save,
        Some(&task),
        &[("payee_supplier_id", &supplier), ("attachment_id", &asset)],
        None,
    )?;
    flow.publish(&task)?;
    flow.accept()?;

    let sale = if case.id == "TC_2890" {
        sales.create_effective("IT-INQUIRY-FEE-UNRELATED", 1)?
    } else {
        let basis = sales.base.request("GET", &format!("{}/sales-basis?round=1", flow.sales()), None)?;
        let selection = &single(&basis, "lines")?["selection"];
        sales.configure_approval()?;
        let pending = sales.base.request("POST", SALES_PATH, Some(&json!({
            "order_no":"IT-SALE-FROM-INQUIRY", "business_type":"GOODS_SERVICE", "customer_id":sales.base.customer_id,
            "idempotency_key":"it-sale-accepted-inquiry-source", "intent":"SUBMIT",
            "inquiry_source":{"inquiry_id":flow.id,"feedback_round":1,"selections":[selection]},
            "draft":sales.editable_draft(1), "evidence_file_asset_ids":[sales.evidence_id],
        })))?;
        expect_field(&pending, "commercial_status", &json!("PENDING_REVIEW"))?;
        sales.approve_submitted(text(&pending, "id")?)?
    };
    let sale_id = text(&sale, "id")?;
    let prior = flow.current()?;
    if case.id == "TC_2890" {
        let response = flow.documented(case, None, &[("unrelated_sales_order_id", sale_id)], None)?;
        expect_field(&response, "code", &json!("BUSINESS_RULE_BLOCKED"))?;
        return unchanged(&flow, &prior);
    }

    let allocation = documented_case("sales_inquiry", "TC_1101")?;
    let candidate = if case.id == "TC_1101" { case } else { &allocation };
    let allocated = flow.documented(candidate, None, &[("sales_order_id", sale_id)], None)?;
    let stored = flow.current()?;
    expect_field(&stored, "version", &allocated["data"]["version"])?;
    let row = single(&stored, "fee_allocations")?;
    expect_field(row, "fee_id", &json!(FEE))?;
    expect_field(row, "sales_order_id", &json!(sale_id))?;
    expect_field(row, "amount", &json!("1.00"))?;
    if case.id == "TC_1101" {
        return Ok(());
    }
    let response = documented_request(session, case, &sales.base.token, &[("sales_order_id", sale_id)])?;
    let row = single(&response["data"], "items")?;
    expect_field(row, "inquiry_id", &json!(flow.id))?;
    expect_field(row, "fee_id", &json!(FEE))?;
    expect_field(row, "feedback_round", &json!(1))?;
    expect_field(row, "available_amount", &json!("1.00"))?;
    expect_field(row, "tax_rate", &json!("0"))?;
    expect_field(row, "unavailable_reason", &Value::Null)?;
    if case.id == "TC_1097" {
        if row.get("payee_supplier_id").is_some() || row.get("payment_term_code").is_some() {
            return Err("financial inquiry candidate disclosed supplier payment data".into());
        }
    } else {
        expect_field(row, "payee_supplier_id", &json!(supplier))?;
        expect_field(row, "payment_term_code", &json!("PERIOD_MONTH_15"))?;
    }
    Ok(())
}

pub(super) fn split_assignment(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let [first, second] = base.product_pair(None)?;
    let (other, token) = buyer_user(&base, "it-inquiry-other-group")?;
    let baseline = documented_case("sales_inquiry", "TC_1076")?;
    let vars = creation_variables(&base, &first, "it-inquiry-split-create")?;
    let mut payload: Value = serde_json::from_str(&bind_template(&baseline.payload, &vars)?)?;
    let lines = payload["data"]["draft"]["lines"].as_array_mut().ok_or("inquiry draft needs lines")?;
    let mut additional = lines[0].clone();
    additional["line_id"] = json!("it-inquiry-line-two");
    additional["sku_id"] = second["id"].clone();
    additional["sku_revision_id"] = second["current_revision_id"].clone();
    additional["sku_code"] = second["sku_no"].clone();
    additional["product_name"] = second["name"].clone();
    additional["allocations"][0]["allocation_id"] = json!("it-allocation-2");
    lines.push(additional);
    let created = base.request("POST", SALES, Some(&payload))?;
    let flow = Inquiry { base: &base, id: text(&created, "inquiry_id")?.to_owned() };
    for (sku, owner) in [(&first, &base.account), (&second, &other)] {
        base.request("POST", "/admin/procurement-responsibility-rules", Some(&json!({
            "rule_type":"SKU", "sku_id":sku["id"], "owner_user_ids":[owner], "strategy":"ROUND_ROBIN", "status":"active",
        })))?;
    }
    let before = flow.current()?;
    let submitted = base.request("POST", &format!("{}/submit", flow.sales()), Some(&json!({
        "command_key":"it-inquiry-split-submit", "expected_version":version(&before)?, "reason":"提交双责任行询价",
    })))?;
    let [_, _] = array(&submitted, "task_ids")? else {
        return Err(format!("expected two real procurement tasks, got {submitted}").into());
    };
    let list_path = format!("{PROCUREMENT}?task_status=open&page=1&page_size=10");
    let own_list = base.request("GET", &list_path, None)?;
    let other_list = data_request(session, "GET", &list_path, &token, None)?;
    let own = array(&own_list, "items")?
        .iter()
        .flat_map(|row| row["work_items"].as_array().into_iter().flatten())
        .find(|task| task["owner_user_id"] == base.account)
        .ok_or("primary task absent")?;
    let other_task = single(single(&other_list, "items")?, "work_items")?;
    expect_field(other_task, "owner_user_id", &json!(other))?;
    expect_field(own, "line_ids", &json!([LINE]))?;
    expect_field(other_task, "line_ids", &json!(["it-inquiry-line-two"]))?;
    let own_id = text(own, "id")?;
    let response = flow.documented(case, Some(own_id), &[("owner_user_id", &other)], None)?;
    expect_field(&response, "code", &json!("BUSINESS_RULE_BLOCKED"))?;
    let persisted = flow.buyer(own_id, &base.token)?;
    expect_field(single(&persisted, "work_items")?, "owner_user_id", &json!(base.account))
}
