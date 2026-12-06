use super::{
    ACCEPTANCES, WarehouseShipment, array, check_message, exercise, failure, must, only, render, text,
};
use crate::cases::file_asset::seed_upload;
use crate::catalog::Case;
use crate::fixture::Result;
use crate::spec::expect_field;
use serde_json::{Value, json};

const KEY: &str = "it-accept";
const REVERSE_KEY: &str = "it-reverse-accept";
const TS: u64 = 1796000100;

pub(super) fn run(case: &Case, stock: &WarehouseShipment<'_>, delivery_id: &str) -> Result<()> {
    let fixture = Acceptance::new(stock, delivery_id)
        .map_err(|error| format!("CSV_BLOCKED shipment prerequisite for acceptance: {error}"))?;
    let fields = fixture.fields(KEY);
    match case.id.as_str() {
        "TC_578" => {
            let response = exercise(case, stock.session(), stock.token(), &fields)?;
            success(&response)?;
            let draft = &response["data"];
            expect_field(draft, "status", &json!("DRAFT"))?;
            expect_field(draft, "sales_order_id", &json!(stock.sale_id))?;
            let detail = fixture.detail(text(draft, "id")?)?;
            quantity(&detail["lines"][0], "accepted_quantity", 1)?;
            quantity(fixture.fact(&fixture.eligible()?)?, "eligible_quantity", 1)
        },
        "TC_580" => {
            let response = exercise(case, stock.session(), stock.token(), &fields)?;
            success(&response)?;
            let eligibility = &response["data"];
            expect_field(eligibility, "sales_order_id", &json!(stock.sale_id))?;
            expect_field(&eligibility["sales_lines"][0], "sales_order_line_id", &json!(stock.line_id))?;
            let fact = fixture.fact(eligibility)?;
            expect_field(fact, "fulfillment_line_id", &json!(fixture.source))?;
            quantity(fact, "eligible_quantity", 1)?;
            expect_field(eligibility, "history", &json!([]))
        },
        "TC_583" | "TC_584" | "TC_585" | "TC_2265" | "TC_2266" | "TC_2267" => commit(case, &fixture),
        "TC_587" | "TC_588" | "TC_589" => post_or_read(case, &fixture),
        _ => reverse_or_evidence(case, &fixture),
    }
}

fn commit(case: &Case, fixture: &Acceptance<'_, '_>) -> Result<()> {
    let mut vars = fixture.fields(KEY).to_vec();
    let alternative;
    if case.id == "TC_2267" {
        alternative = seed_upload(
            fixture.stock.session(),
            fixture.stock.token(),
            "alternative-acceptance.pdf",
            "application/pdf",
            true,
        )?;
        vars.push(("other_acceptance_evidence_asset_id", text(&alternative, "id")?));
    }
    let draft = (case.id == "TC_2265").then(|| fixture.draft()).transpose()?;
    if let Some(draft) = &draft {
        vars.push(("customer_acceptance_id", text(draft, "id")?));
    }
    let mut payload = fixture.payload(case, &vars)?;
    payload["expected_sales_order_version"] = if case.id == "TC_2266" {
        let previous = fixture
            .version
            .as_u64()
            .and_then(|n| n.checked_sub(1))
            .filter(|n| *n > 0)
            .ok_or("sales order fixture did not advance from its initial version")?;
        json!(previous)
    } else {
        fixture.version.clone()
    };
    if let Some(draft) = &draft {
        payload["expected_acceptance_version"] = draft["version"].clone();
    }
    let previous = if matches!(case.id.as_str(), "TC_584" | "TC_2267") {
        let mut original = payload.clone();
        if case.id == "TC_2267" {
            original["evidence_attachment_id"] = json!(fixture.evidence);
        }
        let path = format!("{ACCEPTANCES}/commit");
        Some(
            fixture
                .stock
                .sales
                .base
                .request("POST", &path, Some(&original))
                .map_err(|error| format!("CSV_BLOCKED first acceptance commit prerequisite: {error}"))?,
        )
    } else {
        None
    };
    let response = fixture.request(case, &vars, Some(&payload))?;
    match case.id.as_str() {
        "TC_585" | "TC_2266" => {
            failure(&response, if case.id == "TC_585" { "INVALID_REQUEST" } else { "CONFLICT" })?;
            if case.id == "TC_585" {
                check_message(&response, "通过数量")?;
            }
            expect_field(&fixture.page()?, "total", &json!(0))?;
            quantity(fixture.fact(&fixture.eligible()?)?, "eligible_quantity", 1)
        },
        "TC_2267" => {
            failure(&response, "CONFLICT")?;
            let original = previous.ok_or("fixture omitted first result")?;
            let id = text(&original["acceptance"], "id")?;
            fixture.verify_posted(id)?;
            let saved = fixture.detail(id)?;
            expect_field(&saved["acceptance"], "evidence_attachment_id", &json!(fixture.evidence))
        },
        _ => {
            success(&response)?;
            let receipt = &response["data"];
            let id = text(&receipt["acceptance"], "id")?;
            expect_field(&receipt["acceptance"], "status", &json!("POSTED"))?;
            if let Some(previous) = previous {
                expect_field(&receipt["acceptance"], "id", &previous["acceptance"]["id"])?;
            }
            if let Some(draft) = draft {
                expect_field(&receipt["acceptance"], "id", &draft["id"])?;
            }
            quantity(&receipt["remaining_eligibility"]["sales_lines"][0], "net_accepted_quantity", 1)?;
            fixture.verify_posted(id)
        },
    }
}

fn post_or_read(case: &Case, fixture: &Acceptance<'_, '_>) -> Result<()> {
    let draft = fixture.draft()?;
    let id = text(&draft, "id")?;
    let mut vars = fixture.fields(KEY).to_vec();
    vars.extend([("customer_acceptance_id", id), ("posted_customer_acceptance_id", id)]);
    if case.id == "TC_589" {
        fixture.post(id)?;
    }
    let response = exercise(case, fixture.stock.session(), fixture.stock.token(), &vars)?;
    if case.id == "TC_587" {
        success(&response)?;
        expect_field(&response["data"]["acceptance"], "id", &json!(id))?;
        expect_field(&response["data"]["acceptance"], "sales_order_id", &json!(fixture.stock.sale_id))?;
        return quantity(&response["data"]["lines"][0], "accepted_quantity", 1);
    }
    if case.id == "TC_589" {
        failure(&response, "CONFLICT")?;
    } else {
        success(&response)?;
        expect_field(&response["data"], "status", &json!("POSTED"))?;
    }
    fixture.verify_posted(id)
}

fn reverse_or_evidence(case: &Case, fixture: &Acceptance<'_, '_>) -> Result<()> {
    let posted = fixture.commit().map_err(|e| format!("CSV_BLOCKED accepted original prerequisite: {e}"))?;
    let original = &posted["acceptance"];
    let id = text(original, "id")?;
    let mut vars = fixture.fields(REVERSE_KEY).to_vec();
    vars.push(("customer_acceptance_id", id));
    if case.id == "TC_593" {
        let path = render(&case.url, &vars)?;
        let bearer = format!("Bearer {}", fixture.stock.token());
        let response = fixture.stock.session().send("GET", &path, &[("authorization", &bearer)], None)?;
        response.expect_status("GET", &path, case.expected_status)?;
        let mime = response.headers.get("content-type").and_then(|header| header.to_str().ok());
        return must(
            mime == Some("application/pdf") && response.body == crate::cases::file_asset::PDF,
            "acceptance evidence did not match the uploaded PDF",
        );
    }
    let mut payload = fixture.payload(case, &vars)?;
    payload["expected_version"] = original["version"].clone();
    let first = if matches!(case.id.as_str(), "TC_2268" | "TC_2269") {
        let result = fixture.stock.sales.base.request(
            "POST",
            &format!("{ACCEPTANCES}/{id}/reverse"),
            Some(&payload),
        )?;
        if case.id == "TC_2269" {
            payload["idempotency_key"] = json!("it-stale-reverse");
        }
        Some(result)
    } else {
        None
    };
    let response = fixture.request(case, &vars, Some(&payload))?;
    if case.id == "TC_2269" {
        failure(&response, "CONFLICT")?;
    } else {
        success(&response)?;
        let reversed_id = text(&response["data"], "id")?;
        must(reversed_id != id, "reverse operation reused the original acceptance ID")?;
        if let Some(first) = first {
            expect_field(&response["data"], "id", &first["id"])?;
        }
        expect_field(
            &fixture.detail(reversed_id)?["acceptance"],
            "sales_order_id",
            &json!(fixture.stock.sale_id),
        )?;
    }
    expect_field(&fixture.page()?, "total", &json!(2))?;
    expect_field(&fixture.detail(id)?["acceptance"], "id", &json!(id))?;
    let eligibility = fixture.eligible()?;
    quantity(&eligibility["sales_lines"][0], "net_accepted_quantity", 0)?;
    quantity(fixture.fact(&eligibility)?, "eligible_quantity", 1)
}

struct Acceptance<'a, 's> {
    stock: &'a WarehouseShipment<'s>,
    source: String,
    version: Value,
    evidence: String,
}

impl<'a, 's> Acceptance<'a, 's> {
    fn new(stock: &'a WarehouseShipment<'s>, delivery_id: &str) -> Result<Self> {
        stock.prepare_packing(delivery_id)?;
        stock.post(delivery_id)?;
        let eligibility = stock.get(&format!("{ACCEPTANCES}/eligible?sales_order_id={}", stock.sale_id))?;
        let fact = only(
            array(&eligibility["sales_lines"][0], "fulfillment_facts")?,
            "fulfilled acceptance sources",
        )?;
        let source = text(fact, "fulfillment_line_id")?.to_owned();
        let version = stock.sales.order(&stock.sale_id)?["version"].clone();
        let evidence =
            seed_upload(stock.session(), stock.token(), "acceptance-proof.pdf", "application/pdf", true)?;
        Ok(Self { stock, source, version, evidence: text(&evidence, "id")?.to_owned() })
    }

    fn fields<'b>(&'b self, key: &'b str) -> [(&'b str, &'b str); 5] {
        [
            ("sales_order_id", &self.stock.sale_id),
            ("sales_order_line_id", &self.stock.line_id),
            ("fulfillment_line_id", &self.source),
            ("acceptance_evidence_asset_id", &self.evidence),
            ("idempotency_key", key),
        ]
    }

    fn fact<'b>(&self, body: &'b Value) -> Result<&'b Value> {
        array(&body["sales_lines"][0], "fulfillment_facts")?
            .iter()
            .find(|value| value["fulfillment_line_id"] == self.source)
            .ok_or_else(|| "missing accepted fulfillment fact".into())
    }

    fn eligible(&self) -> Result<Value> {
        self.stock.get(&format!("{ACCEPTANCES}/eligible?sales_order_id={}", self.stock.sale_id))
    }

    fn page(&self) -> Result<Value> {
        self.stock.get(&format!("{ACCEPTANCES}?sales_order_id={}", self.stock.sale_id))
    }

    fn detail(&self, id: &str) -> Result<Value> {
        self.stock.get(&format!("{ACCEPTANCES}/{id}"))
    }

    fn lines(&self, with_quantity: bool) -> Value {
        let mut item = json!({"sales_order_line_id":self.stock.line_id,
            "allocations":[{"fulfillment_line_id":self.source,"fulfillment_fact_type":"DELIVERY","allocated_quantity":"1"}]});
        if with_quantity {
            item["accepted_quantity"] = json!("1");
        }
        json!([item])
    }

    fn draft(&self) -> Result<Value> {
        self.stock
            .sales
            .base
            .request(
                "POST",
                ACCEPTANCES,
                Some(&json!({
                    "sales_order_id":self.stock.sale_id,"accepted_at":TS,"lines":self.lines(true),
                })),
            )
            .map_err(|e| format!("CSV_BLOCKED existing acceptance draft prerequisite: {e}").into())
    }

    fn post(&self, id: &str) -> Result<Value> {
        self.stock
            .sales
            .base
            .request(
                "POST",
                &format!("{ACCEPTANCES}/{id}/post"),
                Some(&json!({
                    "lines":self.lines(false),"evidence_attachment_id":self.evidence,
                })),
            )
            .map_err(|e| format!("CSV_BLOCKED posted acceptance prerequisite: {e}").into())
    }

    fn commit(&self) -> Result<Value> {
        self.stock.sales.base.request("POST",&format!("{ACCEPTANCES}/commit"),Some(&json!({
            "sales_order_id":self.stock.sale_id,"expected_sales_order_version":self.version,"accepted_at":TS,
            "lines":self.lines(true),"idempotency_key":KEY,"evidence_attachment_id":self.evidence,
        })))
    }

    fn payload(&self, case: &Case, vars: &[(&str, &str)]) -> Result<Value> {
        Ok(serde_json::from_str(&render(&case.payload, vars)?)?)
    }

    fn request(&self, case: &Case, vars: &[(&str, &str)], payload: Option<&Value>) -> Result<Value> {
        let path = render(&case.url, vars)?;
        self.stock.session().request(
            &case.method,
            &path,
            Some(self.stock.token()),
            payload,
            case.expected_status,
        )
    }

    fn verify_posted(&self, id: &str) -> Result<()> {
        expect_field(&self.page()?, "total", &json!(1))?;
        let detail = self.detail(id)?;
        expect_field(&detail["acceptance"], "id", &json!(id))?;
        expect_field(&detail["acceptance"], "status", &json!("POSTED"))?;
        let eligibility = self.eligible()?;
        quantity(&eligibility["sales_lines"][0], "net_accepted_quantity", 1)?;
        quantity(self.fact(&eligibility)?, "net_accepted_allocated_quantity", 1)
    }
}

fn success(body: &Value) -> Result<()> {
    expect_field(body, "success", &json!(true))
}

fn quantity(body: &Value, field: &str, expected: u32) -> Result<()> {
    let value = body[field].as_str().and_then(|value| value.parse::<f64>().ok());
    must(
        value == Some(f64::from(expected)),
        &format!("expected {field} quantity {expected}, got {}", body[field]),
    )
}
