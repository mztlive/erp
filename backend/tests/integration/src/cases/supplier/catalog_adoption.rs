//! Supplier source selection, catalog mapping and deployment reference cases.

use super::*;

const CONNECTIONS: &str = "/admin/supplier-api-connections";
const OPERATION: &str = "it-catalog-contract";

pub(super) struct AdoptionFixture {
    supplier: SupplierSetup,
    pub(super) supplier_id: String,
    pub(super) connection_id: String,
    item_id: String,
}

impl AdoptionFixture {
    fn new(session: &TestSession) -> Result<Self> {
        Self::with_mode(session, "catalog")
    }

    fn with_mode(session: &TestSession, mode: &str) -> Result<Self> {
        let source = super::callback_catalog::configured_source(session, mode)?;
        Self::from_source(session, source)
    }

    pub(super) fn from_source(
        session: &TestSession,
        (supplier, supplier_id, connection_id): (SupplierSetup, String, String),
    ) -> Result<Self> {
        let catalog = supplier.send(
            session,
            "GET",
            &format!("{CONNECTIONS}/{connection_id}/catalog?page=1&page_size=10"),
            None,
            200,
        )?;
        let item = array(&catalog["data"], "items")?
            .iter()
            .find(|row| row["spec_id"] == "spec-1")
            .ok_or("expected the isolated catalog observation")?;
        let item_id = string(item, "id")?.to_owned();
        Ok(Self { supplier, supplier_id, connection_id, item_id })
    }

    fn call(&self, session: &TestSession, method: &str, suffix: &str, body: Option<&Value>) -> Result<Value> {
        let path = format!("{CONNECTIONS}/{}/{}", self.connection_id, suffix);
        Ok(self.supplier.send(session, method, &path, body, 200)?["data"].clone())
    }

    fn create_batch(&self, session: &TestSession) -> Result<Value> {
        self.call(
            session,
            "POST",
            "adoption-batches",
            Some(&json!({
                "idempotency_key":OPERATION,"item_ids":[self.item_id]
            })),
        )
    }

    fn batch_preparation(&self, session: &TestSession, id: &str) -> Result<Value> {
        self.call(session, "GET", &format!("adoption-batches/{id}/preparation"), None)
    }

    fn assert_no_offerings(&self, session: &TestSession) -> Result<()> {
        let result = self.supplier.send(
            session,
            "GET",
            &format!("/admin/supplier-offerings?supplier_id={}&page=1&page_size=10", self.supplier_id),
            None,
            200,
        )?;
        expect_field(&result["data"], "items", &json!([]))
    }
}

pub(super) fn batch_queue(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = AdoptionFixture::new(session)?;
    let vars = [
        ("connection_id", fixture.connection_id.as_str()),
        ("operation_key", OPERATION),
        ("catalog_item_id", fixture.item_id.as_str()),
    ];
    let token = Some(fixture.supplier.admin.as_str());
    if matches!(case.id.as_str(), "TC_1321" | "TC_1352") {
        let result = response(case, session, token, &vars)?;
        if case.id == "TC_1352" {
            error(&result, "INVALID_REQUEST", None)?;
            return check(
                fixture.call(session, "GET", "adoption-batches", None)? == json!([]),
                "duplicate source members must not register any batch",
            );
        }
        let original = &result["data"]["batch"];
        expect_field(original, "selected_count", &json!(1))?;
        expect_field(original, "excluded_ids", &json!([]))?;
        expect_field(original, "connection_id", &json!(fixture.connection_id))?;
        let replay = response(case, session, token, &vars)?;
        check(replay["data"]["batch"] == *original, "selection replay must return the identical batch")?;
        let history = fixture.call(session, "GET", "adoption-batches", None)?;
        return check(
            history.as_array().is_some_and(|rows| rows.len() == 1),
            "replay registered a second batch",
        );
    }

    let batch = fixture.create_batch(session)?;
    let id = string(&batch["batch"], "id")?;
    let bound = [vars.as_slice(), &[("adoption_batch_id", id)]].concat();
    let result = response(case, session, token, &bound)?;
    match case.id.as_str() {
        "TC_1317" => {
            expect_field(&result["data"], "id", &json!(id))?;
            expect_field(&result["data"], "selected_count", &json!(1))?;
            expect_field(&result["data"]["preparation"], "status", &json!("QUEUED"))?;
            expect_field(&result["data"]["preparation"], "completed", &json!(0))
        },
        "TC_1319" | "TC_1326" => {
            let field = if case.id == "TC_1319" { "action" } else { "rules.rule.value" };
            error(&result, "REQUEST_FIELD_INVALID", Some(field))?;
            let unchanged = fixture.batch_preparation(session, id)?;
            check(unchanged == batch["batch"], "invalid request modified frozen batch preparation")
        },
        _ => Err(format!("unimplemented batch queue case {}", case.id).into()),
    }
}

pub(super) fn prepared_batch(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = AdoptionFixture::new(session)?;
    let created = if case.id == "TC_1316" {
        fixture.call(
            session,
            "POST",
            "adoption-batches",
            Some(&json!({
                "idempotency_key":OPERATION,"item_ids":[fixture.item_id],"excluded_ids":[fixture.item_id]
            })),
        )?
    } else {
        fixture.create_batch(session)?
    };
    let id = string(&created["batch"], "id")?;
    let tick = session.supplier_catalog_fixture(json!({"operation":"prepare_adoption","batch_id":id}))?;
    expect_field(&tick, "prepared", &json!(true))?;
    let detail_path = format!("adoption-batches/{id}");
    let original = fixture.call(session, "GET", &detail_path, None)?;
    expect_field(&original["batch"], "selection_complete", &json!(true))?;
    expect_field(&original["batch"]["preparation"], "status", &json!("READY"))?;
    let vars = [
        ("connection_id", fixture.connection_id.as_str()),
        ("adoption_batch_id", id),
        ("operation_key", "it-original-adoption-command"),
        ("catalog_item_id", fixture.item_id.as_str()),
    ];
    let token = Some(fixture.supplier.admin.as_str());
    let result = response(case, session, token, &vars)?;
    let data = &result["data"];
    match case.id.as_str() {
        "TC_1316" => {
            expect_field(&data["batch"], "excluded_ids", &json!([fixture.item_id]))?;
            let [row] = array(data, "rows")? else {
                return Err("missing frozen selection member".into());
            };
            expect_field(&row["source"], "id", &json!(fixture.item_id))?;
            string(&row["source"], "spec_id")?;
            expect_field(data, "product_count", &json!(0))
        },
        "TC_1323" => {
            let [row] = array(data, "rows")? else {
                return Err("missing original draft member".into());
            };
            expect_field(&row["source"], "id", &json!(fixture.item_id))?;
            expect_field(row, "status", &json!("DRAFT"))?;
            expect_field(&data["batch"], "id", &json!(id))?;
            expect_field(&data["batch"], "submitted", &json!(false))?;
            expect_field(&data["batch"], "step", &json!("PRICING"))
        },
        "TC_3142" => {
            check(
                original["batch"]["version"].as_u64().is_some_and(|version| version > 1),
                "fixture batch version is not newer",
            )?;
            expect_field(&original["batch"], "work", &Value::Null)?;
            error(&result, "CONFLICT", None)?;
            let stored = fixture.call(session, "GET", &detail_path, None)?;
            check(stored == original, "stale pricing write changed the current draft")
        },
        "TC_3143" => {
            expect_field(data, "status", &json!("NOT_ACCEPTED"))?;
            expect_field(&data["view"]["batch"], "id", &json!(id))?;
            let replay = response(case, session, token, &vars)?;
            expect_field(&replay["data"], "status", &json!("NOT_ACCEPTED"))?;
            fixture.assert_no_offerings(session)
        },
        _ => Err(format!("unimplemented prepared batch case {}", case.id).into()),
    }
}

fn adoption_tick(session: &TestSession, id: &str, phase: &str) -> Result<()> {
    let tick = session
        .supplier_catalog_fixture(json!({"operation":"prepare_adoption","batch_id":id,"phase":phase}))?;
    expect_field(&tick, "prepared", &json!(true))
}

pub(super) fn batch_worker(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(case.id.as_str(), "TC_1318" | "TC_1324") {
        return adoption_worker_retry(case, session);
    }
    let mode = if case.id == "TC_3144" { "catalog_variants" } else { "catalog" };
    let fixture = AdoptionFixture::with_mode(session, mode)?;
    let created = fixture.create_batch(session)?;
    let id = string(&created["batch"], "id")?;
    let detail_path = format!("adoption-batches/{id}");
    let mut vars = vec![
        ("connection_id", fixture.connection_id.as_str()),
        ("adoption_batch_id", id),
        ("catalog_item_id", fixture.item_id.as_str()),
        ("operation_key", "it-adoption-worker-contract"),
    ];
    let token = Some(fixture.supplier.admin.as_str());
    adoption_tick(session, id, "prepare")?;
    let prepared = fixture.call(session, "GET", &detail_path, None)?;
    let unselected;
    if case.id == "TC_3144" {
        let catalog = fixture.call(session, "GET", "catalog?page=1&page_size=10", None)?;
        let item = array(&catalog, "items")?
            .iter()
            .find(|row| row["spec_id"] == "spec-2")
            .ok_or("missing valid unselected catalog fixture member")?;
        unselected = string(item, "id")?.to_owned();
        vars.push(("unselected_catalog_item_id", &unselected));
        let result = response(case, session, token, &vars)?;
        error(&result, "INVALID_REQUEST", None)?;
        let after = fixture.call(session, "GET", &detail_path, None)?;
        check(after == prepared, "unselected submission-result input changed the original batch")?;
        return fixture.assert_no_offerings(session);
    }

    let path = bind_template(&case.url, &vars)?;
    let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
    payload["expected_version"] = prepared["batch"]["version"].clone();
    let result = fixture.supplier.send(session, &case.method, &path, Some(&payload), case.expected_status)?;
    expect_field(&result, "success", &json!(true))?;
    expect_field(&result["data"]["batch"], "id", &json!(id))?;
    adoption_tick(session, id, "work")?;
    let latest = fixture.call(session, "GET", &detail_path, None)?;
    check(
        latest["batch"]["version"].as_u64() > prepared["batch"]["version"].as_u64(),
        "the persisted batch version should advance after actual worker completion",
    )?;
    if case.id == "TC_1325" {
        expect_field(&latest["batch"], "rules", &payload["rules"])?;
        expect_field(&latest["batch"], "step", &json!("DETAILS"))
    } else {
        let review = &latest["batch"]["preview_version"];
        check(
            review.as_u64().is_some(),
            &format!("preview did not publish a version: {}", latest["batch"]["work"]),
        )?;
        let [row] = array(&latest, "rows")? else {
            return Err("expected selected item in preview".into());
        };
        expect_field(&row["source"], "id", &json!(fixture.item_id))?;
        check(
            matches!(row["status"].as_str(), Some("READY" | "DRAFT")),
            &format!("unexpected reviewed row state {}", row["status"]),
        )
    }
}

fn adoption_worker_retry(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = AdoptionFixture::new(session)?;
    let setup = &fixture.supplier;
    let admin = &setup.admin;
    let (user, token) = super::integration_ops::operator(
        session,
        admin,
        "it-supplier-adoption-actor",
        &["supplier_api_connection:catalog_sync", "supplier_offering_cost:detail", "supplier:detail"],
    )
    .map_err(|error| format!("CSV_BLOCKED could not provision scoped original adoption operator: {error}"))?;
    let organization = setup.send(session, "GET", "/admin/org-units", None, 200)?;
    organization_change(
        session,
        admin,
        &organization["data"]["version"],
        "it-adoption-operator-membership",
        json!({"operation":"transfer_member","user_id":user,"org_unit_id":setup.org_id}),
    )?;
    let collection = format!("{CONNECTIONS}/{}/adoption-batches", fixture.connection_id);
    let created = session
        .request(
            "POST",
            &collection,
            Some(&token),
            Some(&json!({
                "idempotency_key":OPERATION,"item_ids":[fixture.item_id]
            })),
            200,
        )
        .map_err(|error| {
            format!("CSV_BLOCKED original scoped operator could not register catalog batch: {error}")
        })?;
    let id = string(&created["data"]["batch"], "id")?;
    let detail_path = format!("adoption-batches/{id}");
    let phase = if case.id == "TC_1324" {
        adoption_tick(session, id, "prepare")?;
        let draft = session.request("GET", &format!("{collection}/{id}"), Some(&token), None, 200)?;
        session.request(
            "PUT",
            &format!("{collection}/{id}"),
            Some(&token),
            Some(&json!({
                "expected_version":draft["data"]["batch"]["version"],"step":"DETAILS",
                "rules":{"mode":"SAME","rule":{"method":"FIXED","value":"15.00"},"minimum_quantity":"100"}
            })),
            200,
        )?;
        "work"
    } else {
        "prepare"
    };
    let account = format!("/admin/admins/{user}");
    setup.send(session, "PUT", &account, Some(&json!({"status":"suspended"})), 200)?;
    let worker_result = adoption_tick(session, id, phase);
    setup.send(session, "PUT", &account, Some(&json!({"status":"active"})), 200)?;
    let failed = fixture.batch_preparation(session, id)?;
    let original = if case.id == "TC_1324" { &failed["work"] } else { &failed["preparation"] };
    if original["status"] != "FAILED" {
        let detail = worker_result.err().map(|error| error.to_string()).unwrap_or_default();
        return Err(format!(
            "CSV_BLOCKED adoption worker failed state not produced, state={}, worker output={detail}",
            original["status"]
        )
        .into());
    }
    let work_id = original["id"].as_str().unwrap_or_default();
    let token = session.login("it-supplier-adoption-actor", session.admin_password())?;
    let result = response(
        case,
        session,
        Some(&token),
        &[
            ("connection_id", fixture.connection_id.as_str()),
            ("adoption_batch_id", id),
            ("batch_work_id", work_id),
        ],
    )?;
    let before = if case.id == "TC_1324" { &result["data"]["batch"] } else { &result["data"] };
    expect_field(before, "id", &json!(id))?;
    let state = if case.id == "TC_1324" { &before["work"] } else { &before["preparation"] };
    if case.id == "TC_1324" {
        expect_field(state, "id", &json!(work_id))?;
        check(
            matches!(state["status"].as_str(), Some("QUEUED" | "RUNNING")),
            &format!("retried batch work did not resume: {}", state["status"]),
        )?;
    } else {
        expect_field(state, "status", &json!("QUEUED"))?;
    }
    adoption_tick(session, id, phase)?;
    if case.id == "TC_1324" {
        let completed = fixture.call(session, "GET", &detail_path, None)?;
        expect_field(&completed["batch"], "step", &json!("DETAILS"))
    } else {
        expect_field(&fixture.batch_preparation(session, id)?["preparation"], "status", &json!("READY"))
    }
}

pub(super) fn real_adoption_source(session: &TestSession) -> Result<AdoptedCatalogSource> {
    adopt_source(session, AdoptionFixture::new(session)?, "10.00")
}

pub(super) fn adopt_source(
    session: &TestSession,
    fixture: AdoptionFixture,
    purchase_price: &str,
) -> Result<AdoptedCatalogSource> {
    let preview = fixture.call(
        session,
        "POST",
        "catalog/adoptions/preview",
        Some(&json!({"item_ids":[fixture.item_id]})),
    )?;
    let preview_id = string(&preview, "preview_id")?;
    let category = fixture.supplier.send(
        session,
        "POST",
        "/admin/product-categories",
        Some(&json!({
            "name":"真实采纳商品分类","product_kind":"PHYSICAL"
        })),
        200,
    )?;
    let unit = fixture.supplier.send(
        session,
        "POST",
        "/admin/unit-of-measures",
        Some(&json!({
            "unit_code":"ERP-IT-ADOPTED-SOURCE","name":"个","symbol":"个","quantity_scale":0
        })),
        200,
    )?;
    let mapping =
        json!({"category_id":category["data"]["id"],"unit_id":unit["data"]["id"],"product_kind":"PHYSICAL"});
    let resolved = fixture.call(
        session,
        "POST",
        &format!("catalog/adoptions/{preview_id}/resolve"),
        Some(&json!({"item_id":fixture.item_id,"mapping":mapping})),
    )?;
    let confirmed = fixture.call(session, "POST", &format!("catalog/adoptions/{preview_id}/confirm"), Some(&json!({
        "idempotency_key":"real-supplier-product-adoption","expected_version":preview["version"],"rows":[{
            "item_id":fixture.item_id,
            "target":{"kind":"AUTO","mapping":mapping,"expected_match":resolved["expected_match"]},
            "terms":{"dropship_supply_price_gross":purchase_price,"input_tax_rate":"0.13","valid_from":BUSINESS_DATE},
            "sales_prices":{"sales_visible_price_gross":"20.00"}
        }]
    })))?;
    let [row] = array(&confirmed, "rows")? else {
        return Err("real adoption receipt missing".into());
    };
    check(
        row["status"] == "SUCCEEDED",
        &format!("real adoption fixture row status={}, message={}", row["status"], row["message"]),
    )?;
    let offering_id = string(row, "offering_id")?;
    fixture.supplier.send(session, "GET", &format!("/admin/supplier-offerings/{offering_id}"), None, 200)?;
    Ok(AdoptedCatalogSource {
        connection_id: fixture.connection_id,
        catalog_id: fixture.item_id,
        product_id: string(row, "product_id")?.to_owned(),
        sku_id: string(row, "sku_id")?.to_owned(),
    })
}

pub(super) fn catalog_selection(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = AdoptionFixture::new(session)?;
    if case.id == "TC_1332" {
        refresh_confirmable_quote(session, &fixture)?;
    }
    let mut preview = Value::Null;
    let mut category = Value::Null;
    let mut unit = Value::Null;
    if matches!(case.id.as_str(), "TC_1332" | "TC_1333") {
        preview = fixture.call(
            session,
            "POST",
            "catalog/adoptions/preview",
            Some(&json!({"item_ids":[fixture.item_id]})),
        )?;
        category = fixture.supplier.send(
            session,
            "POST",
            "/admin/product-categories",
            Some(&json!({
                "name":"采纳建议分类","product_kind":"PHYSICAL"
            })),
            200,
        )?;
        unit = fixture.supplier.send(
            session,
            "POST",
            "/admin/unit-of-measures",
            Some(&json!({
                "unit_code":"IT-CATALOG-UNIT","name":"个","symbol":"个","quantity_scale":0
            })),
            200,
        )?;
    }
    let mut vars = vec![
        ("connection_id", fixture.connection_id.as_str()),
        ("catalog_item_id", fixture.item_id.as_str()),
    ];
    if matches!(case.id.as_str(), "TC_1332" | "TC_1333") {
        vars.extend([
            ("preview_id", string(&preview, "preview_id")?),
            ("category_id", string(&category["data"], "id")?),
            ("unit_id", string(&unit["data"], "id")?),
        ]);
    }
    let resolved;
    if case.id == "TC_1332" {
        let mapping = json!({"category_id":category["data"]["id"],"unit_id":unit["data"]["id"],"product_kind":"PHYSICAL"});
        let id = string(&preview, "preview_id")?;
        resolved = fixture.call(
            session,
            "POST",
            &format!("catalog/adoptions/{id}/resolve"),
            Some(&json!({"item_id":fixture.item_id,"mapping":mapping})),
        )?;
        vars.extend([
            ("operation_key", OPERATION),
            ("catalog_expected_match", string(&resolved, "expected_match")?),
            ("business_date", BUSINESS_DATE),
        ]);
    }
    let result = response(case, session, Some(&fixture.supplier.admin), &vars)?;
    let data = &result["data"];
    if case.id == "TC_1330" {
        string(data, "preview_id")?;
        expect_field(data, "version", &json!(1))?;
        expect_field(data, "total", &json!(1))?;
        let [row] = array(data, "rows")? else {
            return Err("preview does not contain exactly the selected source".into());
        };
        expect_field(&row["item"], "id", &json!(fixture.item_id))?;
        expect_field(row, "adopted", &json!(false))?;
    } else if case.id == "TC_1332" {
        let [row] = array(data, "rows")? else {
            return Err("confirmation must return the result of the selected row".into());
        };
        expect_field(row, "item_id", &json!(fixture.item_id))?;
        check(
            row["status"] == "SUCCEEDED",
            &format!("adoption row status={}, message={}", row["status"], row["message"]),
        )?;
        let id = string(row, "offering_id")?;
        let readback =
            fixture.supplier.send(session, "GET", &format!("/admin/supplier-offerings/{id}"), None, 200)?;
        expect_field(&readback["data"], "supplier_id", &json!(fixture.supplier_id))?;
        expect_field(&readback["data"], "sku_id", &row["sku_id"])?;
        return expect_field(&readback["data"], "source_type", &json!("API"));
    } else {
        expect_field(data, "kind", &json!("CREATE_PRODUCT"))?;
        string(data, "expected_match")?;
    }
    fixture.assert_no_offerings(session)
}

fn refresh_confirmable_quote(session: &TestSession, fixture: &AdoptionFixture) -> Result<()> {
    let mut notification = session.supplier_fixture_status()?["callback_envelope"].clone();
    notification["data"] = json!([{"product_id":"product-1","spec_id":"spec-1","clearing_price":"15.00"}]);
    let body = serde_json::to_vec(&notification)?;
    let path = format!("/callbacks/dangaoshushu/{}/price", fixture.connection_id);
    let receipt = session.send("POST", &path, &[("content-type", "application/json")], Some(&body))?;
    receipt.expect_status("POST", &path, 200)?;
    expect_field(&receipt.json()?, "code", &json!(200))?;
    let tick = session
        .supplier_catalog_fixture(json!({"operation":"tick","price_cents":1500,"fail":false,"due":false}))?;
    expect_field(&tick, "processed", &json!(1))?;
    let catalog = fixture.call(session, "GET", "catalog?page=1&page_size=10", None)?;
    let [item] = array(&catalog, "items")? else {
        return Err("authoritative refreshed quote missing".into());
    };
    check(
        string(item, "purchase_price")?.parse::<f64>()? == 15.0,
        "local upstream must provide the same price used in the documented confirmation",
    )
}

pub(super) fn reference_tickets(case: &Case, session: &TestSession) -> Result<()> {
    let (setup, _, id) = super::callback_catalog::configured_source(session, "callbacks")?;
    let connection = format!("{CONNECTIONS}/{id}");
    let credential = matches!(case.id.as_str(), "TC_1338" | "TC_3155");
    let mut vars = vec![
        ("connection_id", id.as_str()),
        ("dangaoshushu_connection_id", id.as_str()),
        ("operation_key", OPERATION),
    ];
    let reference_result;
    if credential {
        let path = format!("{connection}/dangaoshushu/reference-tickets");
        reference_result = if case.id == "TC_1338" {
            response(case, session, Some(&setup.admin), &vars)?
        } else {
            setup.send(session, "POST", &path, None, 200)?
        };
        let data = &reference_result["data"];
        let endpoint = string(data, "endpoint_ticket")?;
        let secret = string(data, "credential_ticket")?;
        check(endpoint != secret, "reference scopes should produce different tickets")?;
        check(
            data["expires_at"].as_i64().is_some_and(|expires| expires > 0),
            "missing short-lived reference expiry",
        )?;
        assert_no_technical_values(&reference_result)?;
        if case.id == "TC_1338" {
            return Ok(());
        }
        vars.push(("credential_reference_id", secret));
    } else {
        let path = if case.id == "TC_1334" {
            bind_template(&case.url, &vars)?
        } else {
            format!("{connection}/reference-options?kind=endpoint")
        };
        let auth = format!("Bearer {}", setup.admin);
        let result = session.send("GET", &path, &[("authorization", auth.as_str())], None)?;
        result.expect_status("GET", &path, 200)?;
        check(
            result
                .headers
                .get("cache-control")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.contains("no-store")),
            "supplier reference tickets must not be HTTP cached",
        )?;
        reference_result = result.json()?;
        expect_field(&reference_result, "success", &json!(true))?;
        let [option] = array(&reference_result, "data")? else {
            return Err("missing endpoint deployment option".into());
        };
        string(option, "alias")?;
        string(option, "version")?;
        check(
            option["expires_at"].as_i64().is_some_and(|expires| expires > 0),
            "missing short-lived reference expiry",
        )?;
        assert_no_technical_values(&reference_result)?;
        let ticket = string(option, "reference_id")?;
        if case.id == "TC_1334" {
            return Ok(());
        }
        vars.push(("endpoint_reference_id", ticket));
    }

    let initial = setup.send(session, "GET", &connection, None, 200)?;
    let result = response(case, session, Some(&setup.admin), &vars)?;
    let version =
        result["data"]["connection_version"].as_u64().ok_or("missing updated connection version")?;
    check(
        initial["data"]["version"].as_u64().is_some_and(|previous| version > previous),
        "binding should advance connection version",
    )?;
    let detail = setup.send(session, "GET", &connection, None, 200)?;
    expect_field(&detail["data"], "version", &json!(version))?;
    let kind = if credential { "credential" } else { "endpoint" };
    expect_field(&detail["data"]["safe_references"][kind], "state", &json!("BOUND"))?;
    assert_no_technical_values(&result)?;
    assert_no_technical_values(&detail)
}

fn assert_no_technical_values(response: &Value) -> Result<()> {
    let body = response.to_string();
    check(
        !["erp-it-dgss-test-signing-key", "https://127.0.0.1", "config://dangaoshushu/"]
            .iter()
            .any(|value| body.contains(value)),
        "ERP returned a deployment URL, raw credential, or internal reference",
    )
}

fn ready_catalog_batch(session: &TestSession, fixture: &AdoptionFixture) -> Result<Value> {
    let created = fixture.create_batch(session)?;
    let id = string(&created["batch"], "id")?;
    adoption_tick(session, id, "prepare")?;
    let detail_path = format!("adoption-batches/{id}");
    let initial = fixture.call(session, "GET", &detail_path, None)?;
    let category = fixture.supplier.send(
        session,
        "POST",
        "/admin/product-categories",
        Some(&json!({
            "name":"实际采纳商品分类","product_kind":"PHYSICAL"
        })),
        200,
    )?;
    let unit = fixture.supplier.send(
        session,
        "POST",
        "/admin/unit-of-measures",
        Some(&json!({
            "unit_code":"ERP-IT-BATCH-UNIT","name":"个","symbol":"个","quantity_scale":0
        })),
        200,
    )?;
    fixture.call(
        session,
        "PUT",
        &detail_path,
        Some(&json!({
            "expected_version":initial["batch"]["version"],"step":"DETAILS",
            "rules":{"mode":"SAME","rule":{"method":"FIXED","value":"15.00"},"minimum_quantity":"100"},
            "defaults":{"input_tax_rate":"0.13","valid_from":BUSINESS_DATE},
            "items":[{"item_id":fixture.item_id,"mapping":{
                "category_id":category["data"]["id"],"unit_id":unit["data"]["id"],"product_kind":"PHYSICAL"
            }}]
        })),
    )?;
    adoption_tick(session, id, "work")?;
    let drafted = fixture.call(session, "GET", &detail_path, None)?;
    fixture.call(
        session,
        "POST",
        &format!("{detail_path}/preview"),
        Some(&json!({
            "expected_version":drafted["batch"]["version"],"item_ids":[fixture.item_id]
        })),
    )?;
    adoption_tick(session, id, "work")?;
    let prepared = fixture.call(session, "GET", &detail_path, None)?;
    let [row] = array(&prepared, "rows")? else {
        return Err("missing prepared adoption catalog row".into());
    };
    if row["status"] != "READY" {
        return Err(
            format!("CSV_BLOCKED catalog batch fixture did not reach READY: {}", row["messages"]).into()
        );
    }
    Ok(prepared)
}

pub(super) fn confirmed_batch(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = AdoptionFixture::new(session)?;
    let ready = ready_catalog_batch(session, &fixture)?;
    let id = string(&ready["batch"], "id")?;
    let path = format!("adoption-batches/{id}");
    let vars = [
        ("connection_id", fixture.connection_id.as_str()),
        ("adoption_batch_id", id),
        ("catalog_item_id", fixture.item_id.as_str()),
        ("operation_key", "it-confirm-original-catalog-batch"),
    ];
    let payload = json!({"idempotency_key":"it-confirm-original-catalog-batch",
        "expected_version":ready["batch"]["version"],
        "preview_version":ready["batch"]["preview_version"],
        "item_ids":[fixture.item_id]});
    let target = bind_template(&case.url, &vars)?;
    let mut command: Value = if case.payload.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&bind_template(&case.payload, &vars)?)?
    };
    if !command.is_null() {
        command["expected_version"] = payload["expected_version"].clone();
        command["preview_version"] = payload["preview_version"].clone();
    }
    if case.id == "TC_1328" {
        let result =
            fixture.supplier.send(session, &case.method, &target, Some(&command), case.expected_status)?;
        expect_field(&result, "success", &json!(true))?;
        expect_field(&result["data"]["batch"], "submitted", &json!(true))?;
    } else {
        fixture.call(session, "POST", &format!("{path}/submit"), Some(&payload))?;
    }
    adoption_tick(session, id, "execute")?;
    let first = fixture.call(session, "GET", &path, None)?;
    let [row] = array(&first, "rows")? else {
        return Err("missing row after confirmation".into());
    };
    check(
        row["status"] == "SUCCEEDED",
        &format!("confirmed batch row status={}, messages={}", row["status"], row["messages"]),
    )?;
    let offering_id = string(&row["result"], "offering_id")?;
    let result = fixture.supplier.send(
        session,
        &case.method,
        &target,
        (!command.is_null()).then_some(&command),
        case.expected_status,
    )?;
    expect_field(&result, "success", &json!(true))?;
    let latest = if case.id == "TC_1320" {
        expect_field(&result["data"], "status", &json!("ACCEPTED"))?;
        &result["data"]["view"]
    } else {
        &result["data"]
    };
    expect_field(&latest["batch"], "id", &json!(id))?;
    expect_field(&latest["rows"][0]["result"], "offering_id", &json!(offering_id))?;
    let offerings = fixture.supplier.send(
        session,
        "GET",
        &format!("/admin/supplier-offerings?supplier_id={}&page=1&page_size=10", fixture.supplier_id),
        None,
        200,
    )?;
    let [offering] = array(&offerings["data"], "items")? else {
        return Err("confirmation should commit one supplier offering".into());
    };
    expect_field(offering, "id", &json!(offering_id))
}

pub(super) fn adoption_batch_for_personal_tasks(
    session: &TestSession,
    completed: bool,
) -> Result<(String, String)> {
    let fixture = AdoptionFixture::new(session)?;
    let batch = ready_catalog_batch(session, &fixture)?;
    let id = string(&batch["batch"], "id")?.to_owned();
    if completed {
        fixture.call(
            session,
            "POST",
            &format!("adoption-batches/{id}/submit"),
            Some(&json!({
                "idempotency_key":"it-personal-catalog-confirm",
                "expected_version":batch["batch"]["version"],
                "preview_version":batch["batch"]["preview_version"],
                "item_ids":[fixture.item_id]
            })),
        )?;
        adoption_tick(session, &id, "execute")?;
        let final_batch = fixture.call(session, "GET", &format!("adoption-batches/{id}"), None)?;
        expect_field(&final_batch["rows"][0], "status", &json!("SUCCEEDED"))?;
    }
    Ok((fixture.connection_id, id))
}
