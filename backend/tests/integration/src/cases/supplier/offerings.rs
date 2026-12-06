use super::*;

const OFFERINGS: &str = "/admin/supplier-offerings";
const TEMPLATE_ASSIGNMENT: &str = "/admin/supplier-offerings/delivery-template";
const NEXT_DATE: &str = "2025-02-01";

pub(super) fn physical_supplier(fixture: &SupplierSetup, session: &TestSession) -> Result<Value> {
    let mut input = fixture.supplier_profile("physical-supplier-fixture");
    input["capability_codes"] = json!(["physical"]);
    input["capability_owners"] =
        json!([{"capability_code":"physical","owner_user_id":fixture.maintainer_id}]);
    fixture.create_supplier(session, &input)
}

pub(super) fn sku(session: &TestSession, fixture: &SupplierSetup, suffix: &str) -> Result<String> {
    Ok(string(&sku_with_price(session, fixture, suffix, "99.00")?, "id")?.to_owned())
}

pub(super) fn sku_with_price(
    session: &TestSession,
    fixture: &SupplierSetup,
    suffix: &str,
    sales_price: &str,
) -> Result<Value> {
    sku_with_unit(session, fixture, suffix, sales_price, &format!("供给用例单位{suffix}"))
}

pub(super) fn sku_with_unit(
    session: &TestSession,
    fixture: &SupplierSetup,
    suffix: &str,
    sales_price: &str,
    unit_name: &str,
) -> Result<Value> {
    let category = fixture.send(
        session,
        "POST",
        "/admin/product-categories",
        Some(&json!({
            "name":format!("供给用例分类{suffix}"),"product_kind":"PHYSICAL"
        })),
        200,
    )?;
    let brand = fixture.send(
        session,
        "POST",
        "/admin/product-brands",
        Some(&json!({
            "name":format!("供给用例品牌{suffix}")
        })),
        200,
    )?;
    let unit = fixture.send(
        session,
        "POST",
        "/admin/unit-of-measures",
        Some(&json!({
            "unit_code":format!("IT-OFFER-UNIT-{suffix}"),"name":unit_name,"symbol":"件","quantity_scale":0
        })),
        200,
    )?;
    let code = format!("IT-OFFER-PRODUCT-{suffix}");
    let product = fixture.send(session, "POST", "/admin/products", Some(&json!({
        "product_no":code,"product_kind":"PHYSICAL","name":format!("供给用例商品{suffix}"),
        "category_id":string(&category["data"],"id")?,"brand_id":string(&brand["data"],"id")?,
        "status":"active","effective_from":BUSINESS_DATE,"maintainer_user_id":fixture.maintainer_id,
        "change_reason":"创建独立供给夹具","skus":[{"sku_no":code,"name":format!("供给用例商品{suffix}"),
            "base_unit_id":string(&unit["data"],"id")?,"sales_visible_price_gross":sales_price,"spec_entries":[]}],
    })), 200)?;
    let product_id = string(&product["data"], "id")?;
    let result = fixture.send(
        session,
        "GET",
        &format!("/admin/products/{product_id}/skus?page_size=10"),
        None,
        200,
    )?;
    let items = array(&result["data"], "items")?;
    check(items.len() == 1, "test product should have one SKU")?;
    Ok(items[0].clone())
}

fn terms(price: &str, date: &str) -> Value {
    json!({"dropship_supply_price_gross":price,"bulk_supply_price_gross":"12.00","input_tax_rate":"0.13",
        "bulk_minimum_order_quantity":"100","valid_from":date})
}

pub(super) fn offering(
    session: &TestSession,
    fixture: &SupplierSetup,
    supplier_id: &str,
    sku_id: &str,
    suffix: &str,
) -> Result<Value> {
    offering_with_price(session, fixture, supplier_id, sku_id, suffix, "15.00")
}

pub(super) fn offering_with_price(
    session: &TestSession,
    fixture: &SupplierSetup,
    supplier_id: &str,
    sku_id: &str,
    suffix: &str,
    dropship_price: &str,
) -> Result<Value> {
    let result = fixture.send(session, "POST", OFFERINGS, Some(&json!({
        "sku_id":sku_id,"supplier_id":supplier_id,"supplier_sku_code":format!("IT-OFFERING-{suffix}"),
        "source_type":"MANUAL","terms":terms(dropship_price,BUSINESS_DATE),"availability_status":"AVAILABLE",
        "available_quantity":"120","change_reason":"创建独立供给夹具","idempotency_key":format!("it-offering-create-{suffix}"),
    })), 200)?;
    Ok(result["data"].clone())
}

fn detail(session: &TestSession, fixture: &SupplierSetup, id: &str) -> Result<Value> {
    Ok(fixture.send(session, "GET", &format!("{OFFERINGS}/{id}"), None, 200)?["data"].clone())
}

fn history(session: &TestSession, fixture: &SupplierSetup, id: &str) -> Result<Value> {
    Ok(fixture.send(session, "GET", &format!("{OFFERINGS}/{id}/revisions"), None, 200)?["data"].clone())
}

pub(super) fn complete_historical_supply_pause(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = physical_supplier(&fixture, session)?;
    let supplier_id = string(&supplier["data"], "supplier_id")?;
    let sku_id = sku(session, &fixture, "EXCEPTION")?;
    let created = offering(session, &fixture, supplier_id, &sku_id, "EXCEPTION")?;
    let id = string(&created, "offering_id")?;
    let path = format!("{OFFERINGS}/{id}/availability");
    let paused = fixture.send(
        session,
        "POST",
        &path,
        Some(&json!({
            "expected_version": 1, "availability_status": "STOPPED",
            "change_reason": "供应商停止供给", "idempotency_key": "it-supplier-safety-pause-stopped"
        })),
        200,
    )?;
    expect_field(&paused["data"], "availability_status", &json!("STOPPED"))?;
    let before = detail(session, &fixture, id)?;
    expect_field(&before, "availability_status", &json!("STOPPED"))?;
    let created_task = session.seed_supplier_pause_task(id)?;
    let task_id = string(&created_task, "work_item_id")?;
    let task_path = format!("/admin/work-items/{task_id}");
    let open = fixture.send(session, "GET", &task_path, None, 200)?;
    expect_field(&open["data"], "status", &json!("OPEN"))?;
    expect_field(&open["data"], "task_version", &created_task["task_version"])?;
    expect_field(&open["data"], "subject_version", &created_task["subject_version"])?;
    let body = response(
        case,
        session,
        Some(&fixture.admin),
        &[
            ("offering_id", id),
            ("work_item_id", task_id),
            ("task_version", string(&open["data"], "task_version")?),
            ("subject_version", string(&open["data"], "subject_version")?),
            ("operation_key", "it-supplier-safety-pause-acknowledgement"),
        ],
    )?;
    let data = &body["data"];
    expect_field(data, "work_item_id", &json!(task_id))?;
    expect_field(data, "safety_pause_operation_id", &json!(task_id))?;
    expect_field(data, "evidence_reference", &json!("TEST-EVIDENCE-1"))?;
    check(string(data, "message")?.contains("任务已完成"), "missing completed stop review summary")?;
    let completed = fixture.send(session, "GET", &task_path, None, 200)?;
    expect_field(&completed["data"], "status", &json!("COMPLETED"))?;
    expect_field(&completed["data"], "subject_version", &open["data"]["subject_version"])?;
    check(
        string(&completed["data"], "task_version")?.parse::<u64>()?
            > string(&open["data"], "task_version")?.parse::<u64>()?,
        "completed check did not advance the task version",
    )?;
    let after = detail(session, &fixture, id)?;
    expect_field(&after, "availability_status", &before["availability_status"])?;
    expect_field(&after, "availability_version", &before["availability_version"])
}

pub(super) fn template(
    session: &TestSession,
    fixture: &SupplierSetup,
    supplier_id: &str,
    default: bool,
) -> Result<Value> {
    let name = if default { "测试默认模板" } else { "测试例外模板" };
    let result = fixture.send(session, "POST", &format!("/admin/suppliers/{supplier_id}/delivery-templates"),
        Some(&json!({"name":name,"is_default":default,"dropship":{"default_term":"FREIGHT_INCLUDED"},
            "bulk":{"default_term":"FREIGHT_EXTRA","rules":[{"region_code":"440000","term":"FREIGHT_INCLUDED"}]}})),
        200)?;
    Ok(result["data"].clone())
}

pub(super) fn delivery(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = fixture.make_supplier(session)?;
    let supplier_id = string(&supplier["data"], "supplier_id")?;
    let existing = match case.id.as_str() {
        "TC_1404" | "TC_1407" | "TC_1408" | "TC_1409" | "TC_3245" => {
            Some(template(session, &fixture, supplier_id, false)?)
        },
        _ => None,
    };
    let template_id = match &existing {
        Some(existing) => string(existing, "id")?,
        None => "",
    };
    let result = response(
        case,
        session,
        Some(&fixture.admin),
        &[("supplier_id", supplier_id), ("delivery_template_id", template_id)],
    )?;
    let data = &result["data"];
    match case.id.as_str() {
        "TC_1404" => {
            let templates = array(&result, "data")?;
            check(templates.len() == 1, "expected one supplier delivery template")?;
            expect_field(&templates[0], "id", &json!(template_id))?;
            expect_field(&templates[0]["dropship"], "default_term", &json!("FREIGHT_INCLUDED"))?;
            expect_field(&templates[0]["bulk"], "default_term", &json!("FREIGHT_EXTRA"))
        },
        "TC_1405" => {
            expect_field(data, "version", &json!(1))?;
            expect_field(data, "is_default", &json!(true))?;
            expect_field(data, "supplier_id", &json!(supplier_id))?;
            expect_field(&data["bulk"]["rules"][0], "region_code", &json!("440000"))?;
            expect_field(&data["bulk"]["rules"][0], "term", &json!("FREIGHT_INCLUDED"))
        },
        "TC_1406" => {
            error(&result, "INVALID_REQUEST", None)?;
            check(string(&result, "errorMessage")?.contains("地区"), "expected region validation error")
        },
        "TC_1407" => {
            expect_field(data, "id", &json!(template_id))?;
            expect_field(data, "version", &json!(2))?;
            expect_field(data, "name", &json!("华南次日配送"))
        },
        "TC_1408" => {
            expect_field(&result, "data", &Value::Null)?;
            let list = fixture.send(
                session,
                "GET",
                &format!("/admin/suppliers/{supplier_id}/delivery-templates"),
                None,
                200,
            )?;
            expect_field(&list, "data", &json!([]))
        },
        "TC_1409" => error(&result, "REQUEST_FIELD_INVALID", Some("expected_version")),
        "TC_1411" => {
            error(&result, "INVALID_REQUEST", None)?;
            check(
                string(&result, "errorMessage")?.contains("供给"),
                "expected empty offering selection error",
            )
        },
        "TC_3245" => {
            error(&result, "INVALID_REQUEST", None)?;
            check(
                string(&result, "errorMessage")?.contains("版本"),
                "expected required template version error",
            )
        },
        _ => unreachable!(),
    }
}

pub(super) fn manage_offerings(case: &Case, session: &TestSession) -> Result<()> {
    let fixture = SupplierSetup::new(session)?;
    let supplier = physical_supplier(&fixture, session)?;
    let supplier_id = string(&supplier["data"], "supplier_id")?;
    let sku_id = sku(session, &fixture, "ONE")?;
    let primary = if case.id == "TC_1420" {
        None
    } else {
        Some(offering(session, &fixture, supplier_id, &sku_id, "ONE")?)
    };
    let id = match &primary {
        Some(primary) => string(primary, "offering_id")?,
        None => "",
    };
    let secondary = if case.id == "TC_3248" {
        let second_sku = sku(session, &fixture, "TWO")?;
        Some(offering(session, &fixture, supplier_id, &second_sku, "TWO")?)
    } else {
        None
    };
    let other = match &secondary {
        Some(secondary) => string(secondary, "offering_id")?,
        None => "",
    };
    if matches!(case.id.as_str(), "TC_1413" | "TC_3250") {
        fixture.send(
            session,
            "POST",
            &format!("{OFFERINGS}/{id}/revisions"),
            Some(&json!({
                "expected_revision_no":1,"terms":terms("17.00",NEXT_DATE),"change_reason":"预置第二修订",
                "idempotency_key":"prior-offering-revision"
            })),
            200,
        )?;
    }
    let mut template_fixture = None;
    let mut default_template = None;
    if matches!(case.id.as_str(), "TC_1410" | "TC_3246") {
        template_fixture = Some(template(session, &fixture, supplier_id, false)?);
        if case.id == "TC_3246" {
            default_template = Some(template(session, &fixture, supplier_id, true)?);
            fixture.send(
                session,
                "POST",
                TEMPLATE_ASSIGNMENT,
                Some(&json!({"offering_ids":[id],"template_id":template_fixture.as_ref().unwrap()["id"]})),
                200,
            )?;
        }
    }
    let template_id = match &template_fixture {
        Some(template) => string(template, "id")?,
        None => "",
    };
    let target = if matches!(case.id.as_str(), "TC_1417" | "TC_1426") {
        super::profiles::qualified_maintainer(session, &fixture)?
    } else {
        String::new()
    };
    let bindings = [
        ("supplier_id", supplier_id),
        ("sku_id", sku_id.as_str()),
        ("supplier_sku_code", "IT-OFFERING-ONE"),
        ("business_date", BUSINESS_DATE),
        ("next_business_date", NEXT_DATE),
        ("offering_id", id),
        ("other_offering_id", other),
        ("operation_key", "supplier-offering-case-primary"),
        ("other_operation_key", "supplier-offering-case-secondary"),
        ("delivery_template_id", template_id),
        ("qualified_owner_id", target.as_str()),
    ];
    let first = if case.id == "TC_3249" {
        response(case, session, Some(&fixture.admin), &bindings)?;
        Some(detail(session, &fixture, id)?)
    } else {
        None
    };
    let result = response(case, session, Some(&fixture.admin), &bindings)?;
    let data = &result["data"];
    match case.id.as_str() {
        "TC_1410" | "TC_3246" => {
            expect_field(data, "updated_count", &json!(1))?;
            let expected = match &default_template {
                Some(template) => &template["id"],
                None => &template_fixture.as_ref().unwrap()["id"],
            };
            let record = detail(session, &fixture, id)?;
            expect_field(&record["delivery_template"], "template_id", expected)
        },
        "TC_1412" => verify_offering(data, id),
        "TC_1413" => {
            let items = array(data, "items")?;
            check(items.len() == 1, "history before revision 2 must contain only revision 1")?;
            expect_field(&items[0], "revision_no", &json!(1))
        },
        "TC_1415" => {
            let items = array(data, "items")?;
            check(items.len() == 1, "availability query must return only the fixture offering")?;
            expect_field(&items[0], "id", &json!(id))?;
            expect_field(&items[0], "supplier_id", &json!(supplier_id))?;
            expect_field(&items[0], "availability_status", &json!("AVAILABLE"))?;
            expect_field(data, "total", &json!(1))
        },
        "TC_1417" => {
            let candidates = array(&result, "data")?;
            check(
                candidates.iter().any(|person| person["user_id"] == target),
                "qualified offering maintainer missing",
            )
        },
        "TC_1418" => {
            expect_field(&data["rows"][0], "status", &json!("READY"))?;
            check(
                array(&history(session, &fixture, id)?, "items")?.len() == 1,
                "preflight must preserve original history",
            )
        },
        "TC_1419" | "TC_1423" | "TC_3249" => {
            let record = detail(session, &fixture, id)?;
            expect_field(&record, "available_quantity", &json!("90"))?;
            if case.id != "TC_1423" {
                expect_field(&data["rows"][0], "row_id", &json!("line-1"))?;
                expect_field(&data["rows"][0], "status", &json!("SUCCEEDED"))?;
            }
            let expected =
                first.as_ref().map(|first| first["availability_version"].clone()).unwrap_or(json!(2));
            expect_field(&record, "availability_version", &expected)
        },
        "TC_1420" => {
            expect_field(data, "revision_no", &json!(1))?;
            string(data, "revision_id")?;
            string(data, "availability_id")?;
            let id = string(data, "offering_id")?;
            let record = detail(session, &fixture, id)?;
            verify_offering(&record, id)?;
            expect_field(&record, "supplier_sku_code", &json!("IT-OFFERING-ONE"))
        },
        "TC_1422" => {
            expect_field(data, "revision_no", &json!(2))?;
            let history = history(session, &fixture, id)?;
            let items = array(&history, "items")?;
            check(items.len() == 2, "expected retained first revision and new terms")?;
            expect_field(&items[0], "revision_no", &json!(2))?;
            expect_field(&items[1], "revision_no", &json!(1))
        },
        "TC_1426" => {
            expect_field(data, "offering_id", &json!(id))?;
            expect_field(data, "maintainer_user_id", &json!(target))?;
            expect_field(&detail(session, &fixture, id)?, "maintainer_user_id", &json!(target))
        },
        "TC_3247" => {
            error(&result, "INVALID_REQUEST", None)?;
            expect_field(&detail(session, &fixture, id)?, "availability_version", &json!(1))
        },
        "TC_3248" => {
            expect_field(&data["rows"][0], "status", &json!("READY"))?;
            expect_field(&data["rows"][1], "status", &json!("INVALID"))?;
            for offering in [id, other] {
                let record = detail(session, &fixture, offering)?;
                expect_field(&record, "availability_version", &json!(1))?;
                expect_field(&record, "available_quantity", &json!("120"))?;
            }
            Ok(())
        },
        "TC_3250" => {
            error(&result, "CONFLICT", None)?;
            expect_field(&detail(session, &fixture, id)?, "current_revision_no", &json!(2))
        },
        _ => unreachable!(),
    }
}

fn verify_offering(record: &Value, id: &str) -> Result<()> {
    expect_field(record, "id", &json!(id))?;
    expect_field(record, "current_revision_no", &json!(1))?;
    expect_field(record, "availability_status", &json!("AVAILABLE"))?;
    expect_field(record, "available_quantity", &json!("120"))?;
    string(record, "dropship_supply_price_gross")?;
    check(record.get("delivery_template").is_some(), "expected offering delivery projection")
}
