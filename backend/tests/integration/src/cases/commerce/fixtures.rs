use serde_json::{Value, json};

use crate::client::TestSession;
use crate::fixture::Result;

use super::{array, data_request, text, version};

pub const CUSTOMER_NAME: &str = "集成测试商务客户";
pub const PRODUCT_NAME: &str = "集成测试实体商品";
pub const SKU_CODE: &str = "IT-COMMERCE-SKU";
pub const UNIT_CODE: &str = "ITCOM";

#[derive(Clone)]
pub struct CommerceFixture<'a> {
    pub session: &'a TestSession,
    pub token: String,
    pub account: String,
    pub org_id: String,
    pub customer_id: String,
}

impl<'a> CommerceFixture<'a> {
    pub fn new(session: &'a TestSession) -> Result<Self> {
        let token = session.login_admin()?;
        let profile = data_request(session, "GET", "/account/profile", &token, None)?;
        let account = text(&profile, "userid")?.to_owned();
        let org = data_request(session, "GET", "/admin/org-units", &token, None)?;
        let created = data_request(
            session,
            "POST",
            "/admin/org-units/change",
            &token,
            Some(&json!({
                "expected_version": org["version"],
                "idempotency_key": "it-commerce-org-create",
                "reason": "商务集成测试归属",
                "change": {"operation": "create_unit", "name": "商务集成测试部门", "kind": "department"},
            })),
        )?;
        let department = array(&created["after"], "units")?
            .iter()
            .find(|unit| unit["name"] == "商务集成测试部门")
            .ok_or("created department was absent from the change receipt")?;
        let org_id = text(department, "id")?.to_owned();
        data_request(
            session,
            "POST",
            "/admin/org-units/change",
            &token,
            Some(&json!({
                "expected_version": created["after"]["version"],
                "idempotency_key": "it-commerce-org-transfer",
                "reason": "商务集成测试归属",
                "change": {"operation": "transfer_member", "user_id": account, "org_unit_id": org_id},
            })),
        )?;
        let party = data_request(
            session,
            "POST",
            "/admin/parties",
            &token,
            Some(&json!({
                "party_no": "IT-COMMERCE-PARTY",
                "legal_name": CUSTOMER_NAME,
                "change_reason": "商务集成测试建档",
            })),
        )?;
        let customer = data_request(
            session,
            "POST",
            "/admin/customers",
            &token,
            Some(&json!({
                "party_id": party["id"],
                "customer_no": "IT-COMMERCE-CUSTOMER",
                "valid_from": "2026-01-01",
                "change_reason": "商务集成测试建档",
            })),
        )?;
        let customer_id = text(&customer, "id")?.to_owned();
        Ok(Self { session, token, account, org_id, customer_id })
    }

    pub fn product(&self) -> Result<Value> {
        self.product_with_image(None)
    }

    pub fn product_with_image(&self, image: Option<&str>) -> Result<Value> {
        let [sku] = self.products([(SKU_CODE, PRODUCT_NAME, "20.00")], image)?;
        Ok(sku)
    }

    fn product_with_name(&self, name: &str) -> Result<Value> {
        let [sku] = self.products([(SKU_CODE, name, "20.00")], None)?;
        Ok(sku)
    }

    pub fn product_pair(&self, image: Option<&str>) -> Result<[Value; 2]> {
        self.products(
            [(SKU_CODE, PRODUCT_NAME, "20.00"), ("IT-COMMERCE-SKU-2", "集成测试套餐商品", "25.00")],
            image,
        )
    }

    fn products<const N: usize>(
        &self,
        descriptions: [(&str, &str, &str); N],
        image: Option<&str>,
    ) -> Result<[Value; N]> {
        let category = self.request(
            "POST",
            "/admin/product-categories",
            Some(&json!({
                "name": "集成测试商品类", "product_kind": "PHYSICAL",
            })),
        )?;
        let brand = self.request("POST", "/admin/product-brands", Some(&json!({"name": "集成测试品牌"})))?;
        let unit = self.request(
            "POST",
            "/admin/unit-of-measures",
            Some(&json!({
                "unit_code": UNIT_CODE, "name": "集测件", "symbol": "件", "quantity_scale": 0,
            })),
        )?;
        let mut skus = Vec::with_capacity(N);
        for (code, name, price) in descriptions {
            skus.push(self.create_catalog_sku([&category, &brand, &unit], (code, name, price), image)?);
        }
        self.make_sellable(&skus)?;
        skus.try_into().map_err(|_| "unexpected number of created fixture SKUs".into())
    }

    fn create_catalog_sku(
        &self,
        [category, brand, unit]: [&Value; 3],
        (code, name, price): (&str, &str, &str),
        image: Option<&str>,
    ) -> Result<Value> {
        let product = self.request(
            "POST",
            "/admin/products",
            Some(&json!({
                "product_kind": "PHYSICAL",
                "name": name,
                "category_id": category["id"],
                "brand_id": brand["id"],
                "effective_from": "2026-01-01",
                "skus": [{
                    "sku_no": code, "name": name, "base_unit_id": unit["id"],
                    "sales_visible_price_gross": price, "main_image_asset_id": image,
                }],
            })),
        )?;
        let path = format!("/admin/products/{}/skus?page=1&page_size=10", text(&product, "id")?);
        let skus = self.request("GET", &path, None)?;
        let [sku] = array(&skus, "items")? else {
            return Err("expected exactly one fixture SKU".into());
        };
        if sku["listing_status"] != "listed" {
            self.request(
                "PUT",
                &format!("/admin/skus/{}/listing-status", text(sku, "id")?),
                Some(&json!({
                    "version": version(sku)?, "listing_status": "listed",
                })),
            )?;
        }
        Ok(sku.clone())
    }

    fn make_sellable(&self, skus: &[Value]) -> Result<()> {
        let company_id = self.settlement_company()?;
        let supplier = self.request("POST", "/admin/supplier-profiles", Some(&json!({
            "idempotency_key": "it-commerce-supplier",
            "party_no": "IT-COMMERCE-SUPPLIER-PARTY", "supplier_no": "IT-COMMERCE-SUPPLIER",
            "legal_name": "集成测试商务供应商", "settlement_mode": "monthly", "reconciliation_cycle": "monthly",
            "payment_term_snapshot": "PERIOD_MONTH_15", "invoice_type": "vat_special", "invoice_tax_rate": "0.13",
            "signing_entity_party_id": company_id, "payment_entity_party_id": company_id,
            "maintainer_user_id": self.account, "capability_codes": ["physical"], "qualifications": [],
            "capability_owners": [{"capability_code": "physical", "owner_user_id": self.account}],
            "effective_from": "2026-01-01", "change_reason": "商务集成测试有效供给",
        })))?;
        for sku in skus {
            let code = text(sku, "sku_no")?;
            self.request(
                "POST",
                "/admin/supplier-offerings",
                Some(&json!({
                "sku_id": sku["id"], "supplier_id": supplier["supplier_id"],
                "supplier_sku_code": code, "source_type": "MANUAL",
                "terms": {
                    "dropship_supply_price_gross": "15.00", "bulk_supply_price_gross": "12.00",
                    "input_tax_rate": "0.13", "bulk_minimum_order_quantity": "10", "valid_from": "2026-01-01",
                },
                "availability_status": "AVAILABLE", "available_quantity": "120",
                "change_reason": "商务集成测试有效供给", "idempotency_key": format!("it-commerce-offering-{code}"),
                })),
            )?;
        }
        Ok(())
    }

    pub fn settlement_company(&self) -> Result<String> {
        let company = self.request(
            "POST",
            "/admin/companies",
            Some(&json!({
                "party_no": "IT-COMMERCE-COMPANY", "legal_name": "集成测试商务结算公司", "status": "active",
            })),
        )?;
        Ok(text(&company, "id")?.to_owned())
    }

    pub fn request(&self, method: &str, path: &str, payload: Option<&Value>) -> Result<Value> {
        data_request(self.session, method, path, &self.token, payload)
    }
}

pub const SALES_PATH: &str = "/admin/sales-orders";
pub const PAYMENT_TERM_CODE: &str = "POSTPAY_NET15";
pub const PAYMENT_TERM_NAME: &str = "货到 15 天";
pub const PDF: &[u8] = include_bytes!("../../../../../../e2e/fixtures/sample-contract.pdf");
const BOUNDARY: &str = "erp-it-commerce-multipart";

#[derive(Default)]
pub struct Multipart(Vec<u8>);

impl Multipart {
    pub fn text(&mut self, name: &str, value: &str) {
        self.0.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    }

    pub fn file(&mut self, name: &str, filename: &str, mime: &str, bytes: &[u8]) {
        self.0.extend_from_slice(format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {mime}\r\n\r\n"
        ).as_bytes());
        self.0.extend_from_slice(bytes);
        self.0.extend_from_slice(b"\r\n");
    }

    pub fn send(
        mut self,
        session: &TestSession,
        method: &str,
        path: &str,
        token: &str,
    ) -> Result<crate::client::HttpResponse> {
        self.0.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        let authorization = format!("Bearer {token}");
        let content_type = format!("multipart/form-data; boundary={BOUNDARY}");
        session.send(
            method,
            path,
            &[("authorization", &authorization), ("content-type", &content_type)],
            Some(&self.0),
        )
    }
}

pub struct SalesFixture<'a> {
    pub base: CommerceFixture<'a>,
    pub sku: Value,
    pub evidence_id: String,
    pub company_id: String,
    approver: std::cell::OnceCell<String>,
}

impl<'a> SalesFixture<'a> {
    pub fn new(session: &'a TestSession) -> Result<Self> {
        Self::new_with_product_name(session, PRODUCT_NAME)
    }

    pub fn new_with_product_name(session: &'a TestSession, name: &str) -> Result<Self> {
        let base = CommerceFixture::new(session)?;
        let sku = base.product_with_name(name)?;
        let company_id = base.settlement_company()?;
        let evidence_id = base.upload_pdf("sales-order-evidence.pdf")?;
        Ok(Self { base, sku, evidence_id, company_id, approver: std::cell::OnceCell::new() })
    }

    pub fn editable_draft(&self, quantity: u64) -> Value {
        let fulfillment_due_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time after UNIX epoch")
            .as_secs()
            + 14 * 86400;
        json!({
            "editor_user_id": self.base.account,
            "no_contract_terms": {
                "settlement_party_id": self.company_id, "payment_term_code": PAYMENT_TERM_CODE,
                "payment_term_name": PAYMENT_TERM_NAME, "invoice_type": "增值税专用发票", "tax_point": "13",
            },
            "lines": [{
                "line_no": 1, "line_type": "GOODS_SERVICE", "sales_tax_rate": "0.13",
                "input_tax_rate": "0.13", "tax_rate": "0.13", "rejected_quantity": "0",
                "item_name_snapshot": self.sku["name"],
                "goods": {
                    "sku_id": self.sku["id"], "sku_revision_id": self.sku["current_revision_id"],
                    "fulfillment_due_at": fulfillment_due_at, "quantity": quantity.to_string(),
                    "base_unit_code": UNIT_CODE, "unit_price_gross": "20.00", "procurement_supply_price_gross": "12.00",
                },
            }],
        })
    }

    pub fn create_draft(&self, order_no: &str, quantity: u64) -> Result<Value> {
        self.create_draft_with(order_no, &self.editable_draft(quantity))
    }

    fn create_draft_with(&self, order_no: &str, draft: &Value) -> Result<Value> {
        self.configure_approval()?;
        self.base.request(
            "POST",
            SALES_PATH,
            Some(&json!({
                "order_no": order_no, "business_type": "GOODS_SERVICE", "customer_id": self.base.customer_id,
                "idempotency_key": format!("it-sales-create-{order_no}"), "intent": "SAVE_DRAFT",
                "evidence_file_asset_ids": [self.evidence_id], "draft": draft,
            })),
        )
    }

    pub fn create_effective(&self, order_no: &str, quantity: u64) -> Result<Value> {
        self.create_effective_with_draft(order_no, &self.editable_draft(quantity))
    }

    pub fn create_effective_with_draft(&self, order_no: &str, draft: &Value) -> Result<Value> {
        let created = self.create_draft_with(order_no, draft)?;
        let id = text(&created, "id")?;
        self.base.request(
            "POST",
            &format!("{SALES_PATH}/{id}/submit"),
            Some(&json!({
                "version": version(&created)?, "idempotency_key": format!("it-sales-submit-{order_no}"),
                "draft": draft, "customer_id": self.base.customer_id,
            })),
        )?;
        self.approve_submitted(id)
    }

    pub fn approve_submitted(&self, id: &str) -> Result<Value> {
        let approver = self.configure_approval()?;
        self.base.drain_resource_grants()?;
        let details = data_request(
            self.base.session,
            "GET",
            &format!(
                "/admin/work-items?scope=mine&work_item_type=DOCUMENT_APPROVAL&sales_order_ids={id}&page=1&page_size=10"
            ),
            approver,
            None,
        )?;
        let [task] = array(&details, "items")? else {
            return Err(format!("expected the assigned sales approval task, got {details}").into());
        };
        let approved = data_request(
            self.base.session,
            "POST",
            "/admin/approval-decisions",
            approver,
            Some(&json!({
                "work_item_id": text(task, "id")?, "expected_task_version": task["task_version"],
                "decision": "APPROVE", "idempotency_key": format!("it-sales-approve-{id}"),
            })),
        )?;
        crate::spec::expect_field(&approved, "instance_status", &json!("APPROVED"))?;
        let order = self.order(id)?;
        crate::spec::expect_field(&order, "commercial_status", &json!("EFFECTIVE"))?;
        Ok(order)
    }

    pub fn order(&self, id: &str) -> Result<Value> {
        self.base.request("GET", &format!("{SALES_PATH}/{id}"), None)
    }

    pub fn configure_approval(&self) -> Result<&str> {
        if let Some(token) = self.approver.get() {
            return Ok(token);
        }
        self.base.request(
            "POST",
            "/admin/procurement-responsibility-rules",
            Some(&json!({
                "rule_type": "DEFAULT_DISPATCHER", "owner_user_ids": [self.base.account],
                "strategy": "ROUND_ROBIN", "status": "active",
            })),
        )?;
        let (approver, token) = self.base.provision(
            "it-sales-approver",
            &[
                "approval_instance:read",
                "approval_instance:decide",
                "sales_order:detail",
                "work_item:list",
                "work_item:detail",
            ],
        )?;
        self.base.publish_approval("sales_order", &approver)?;
        self.approver.set(token).map_err(|_| "sales approval fixture assigned twice")?;
        Ok(self.approver.get().expect("configured approval token"))
    }
}

impl CommerceFixture<'_> {
    pub fn drain_resource_grants(&self) -> Result<()> {
        for _ in 0..20 {
            if !self.session.tick_resource_grants()? {
                return Ok(());
            }
        }
        Err("sales resource-grant fixture did not drain within 20 worker passes".into())
    }

    pub fn upload_pdf(&self, filename: &str) -> Result<String> {
        let mut form = Multipart::default();
        form.file("file", filename, "application/pdf", PDF);
        let path = "/admin/file-assets/upload";
        let response = form.send(self.session, "POST", path, &self.token)?;
        response.expect_status("POST", path, 200)?;
        Ok(text(&response.json()?["data"], "id")?.to_owned())
    }

    pub fn provision(&self, login: &str, permissions: &[&str]) -> Result<(String, String)> {
        let role =
            self.request("POST", "/admin/roles", Some(&json!({"name": login, "permissions": permissions})))?;
        self.request("POST", "/admin/admins", Some(&json!({
            "account": login, "name": login, "password": self.session.admin_password(), "role_ids": [role],
        })))?;
        let token = self.session.login(login, self.session.admin_password())?;
        let profile = data_request(self.session, "GET", "/account/profile", &token, None)?;
        Ok((text(&profile, "userid")?.to_owned(), token))
    }

    pub fn publish_approval(&self, document_type: &str, approver: &str) -> Result<()> {
        let path = "/admin/approval-process-definitions";
        let draft = self.request(
            "POST",
            &format!("{path}/drafts"),
            Some(&json!({
                "document_type": document_type, "name": format!("集成测试 {document_type} 审批"),
                "draft_source": "EMPTY", "idempotency_key": format!("it-create-{document_type}-definition"),
            })),
        )?;
        let id = text(&draft, "definition_id")?;
        let updated = self.request(
            "PUT",
            &format!("{path}/{id}/nodes"),
            Some(&json!({
                "expected_definition_lock_version": draft["definition_lock_version"].to_string(),
                "idempotency_key": format!("it-save-{document_type}-nodes"),
                "nodes": [{"node_name": "集成复核", "display_order": 1, "assignee_user_id": approver}],
            })),
        )?;
        let published = self.request(
            "POST",
            &format!("{path}/{id}/publish"),
            Some(&json!({
                "expected_definition_lock_version": updated["definition_lock_version"].to_string(),
                "idempotency_key": format!("it-publish-{document_type}-definition"),
            })),
        )?;
        crate::spec::expect_field(&published, "status", &json!("PUBLISHED"))
    }
}
