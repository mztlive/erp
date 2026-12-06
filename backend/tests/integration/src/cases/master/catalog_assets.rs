use serde_json::{Value, json};

use super::dictionary::BRAND;
use super::products::{Inputs, PRODUCTS, ProductRead};
use super::{Admin, changed, customer, empty, error, number, one, page, payload, text};
use crate::cases::file_asset::PNG;
use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{bind_template, expect_field};

const BOUNDARY: &str = "erp-it-catalog-multipart";

#[derive(Default)]
pub(super) struct Multipart {
    data: Vec<u8>,
}

impl Multipart {
    pub(super) fn text(&mut self, name: &str, value: &str) {
        self.data.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    }

    pub(super) fn file(&mut self, name: &str, filename: &str, content_type: &str, bytes: &[u8]) {
        self.data.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n").as_bytes());
        self.data.extend_from_slice(bytes);
        self.data.extend_from_slice(b"\r\n");
    }

    pub(super) fn send(mut self, admin: &Admin<'_>, method: &str, path: &str) -> Result<HttpResponse> {
        self.data.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        let authorization = format!("Bearer {}", admin.token);
        let content_type = format!("multipart/form-data; boundary={BOUNDARY}");
        admin.session.send(
            method,
            path,
            &[("authorization", &authorization), ("content-type", &content_type)],
            Some(&self.data),
        )
    }
}

pub(super) fn image_case(
    case: &Case,
    admin: &Admin<'_>,
    vars: &[(&str, &str)],
    numbers: &[(&str, u64)],
) -> Result<Value> {
    let extras = [("brand_logo", "fixture.png"), ("product_image", "fixture.png")];
    let mut vars = vars.to_vec();
    vars.extend(extras);
    let description = payload(case, &vars, numbers)?.ok_or("expected multipart fixture description")?;
    let parts = description["multipart"].as_array().ok_or("expected multipart parts")?;
    let mut form = Multipart::default();
    for part in parts {
        let name = text(part, "name")?;
        if let Some(value) = part.get("value") {
            form.text(name, &value.to_string());
        } else {
            form.file(name, text(part, "filename")?, text(part, "content_type")?, PNG);
        }
    }
    let path = bind_template(&case.url, &vars)?;
    let response = form.send(admin, &case.method, &path)?;
    response.expect_status(&case.method, &path, case.expected_status)?;
    let response = response.json()?;
    expect_field(&response, "success", &json!(case.expected_status < 400))?;
    Ok(response)
}

pub(super) fn run(case: &Case, session: &TestSession) -> Result<()> {
    let admin = Admin::login(session)?;
    if case.url.starts_with(BRAND) {
        return verify_brand(case, &admin);
    }
    verify_product(case, &admin)
}

fn verify_brand(case: &Case, admin: &Admin<'_>) -> Result<()> {
    let uploader =
        admin.with_permissions(&["product_brand:create", "product_brand:update", "file_asset:create"])?;
    let original = if case.method == "PUT" {
        admin.send("POST", BRAND, &json!({"brand_code": "IT-MEDIA-BRAND", "name": "原始品牌图片资料"}))?
    } else {
        Value::Null
    };
    let vars =
        if case.method == "PUT" { vec![("product_brand_id", text(&original, "id")?)] } else { Vec::new() };
    let record_version = original["version"].as_u64().unwrap_or(1);
    let response = image_case(case, &uploader, &vars, &[("record_version", record_version)])?;
    let data = &response["data"];
    let all = admin.get(BRAND)?;
    if case.expected_status == 400 {
        verify_missing_command(&response)?;
        if case.method == "POST" {
            return empty(&all);
        }
        let actual = one(&all, 20)?;
        expect_field(actual, "id", &original["id"])?;
        expect_field(actual, "version", &original["version"])?;
        return expect_field(actual, "logo_asset_id", &Value::Null);
    }
    let id = text(data, "id")?;
    let asset = text(data, "logo_asset_id")?;
    let saved = one(&all, 20)?;
    expect_field(saved, "id", &json!(id))?;
    expect_field(saved, "logo_asset_id", &json!(asset))?;
    verify_png(admin, asset, "brand_logo.png")?;
    if case.method == "PUT" {
        changed(&original, saved)?;
    }
    Ok(())
}

fn verify_product(case: &Case, admin: &Admin<'_>) -> Result<()> {
    customer::enroll_admin(admin)?;
    let uploader = admin.with_permissions(&["product:create", "product:update", "file_asset:create"])?;
    customer::enroll_test_account(admin, &uploader)?;
    let inputs = Inputs::create(admin, "PHYSICAL")?;
    let mut vars = inputs.variables()?;
    let original = if case.method == "PUT" {
        let product = inputs.create_product(&uploader)?;
        Some(ProductRead::load(admin, text(&product, "id")?)?)
    } else {
        None
    };
    let version = if let Some(original) = &original {
        vars.extend(original.variables()?);
        number(&original.product, "version")?
    } else {
        1
    };
    let response = image_case(case, &uploader, &vars, &[("record_version", version)])?;
    if case.expected_status == 400 {
        verify_missing_command(&response)?;
        if let Some(original) = &original {
            let saved = ProductRead::load(admin, text(&original.product, "id")?)?;
            expect_field(&saved.product, "current_revision_id", &original.product["current_revision_id"])?;
        } else {
            empty(&admin.get(PRODUCTS)?)?;
        }
        return empty(&admin.get("/admin/file-assets?file_name=product_image")?);
    }
    let data = &response["data"];
    let id = text(data, "id")?;
    let saved = admin.get(&format!("{PRODUCTS}/{id}"))?;
    expect_field(&saved, "current_revision_id", &data["current_revision_id"])?;
    let revisions = admin.get(&format!("{PRODUCTS}/{id}/revisions"))?;
    let revision = page(&revisions, 1, 100)?
        .iter()
        .find(|row| row["id"] == data["current_revision_id"])
        .ok_or("saved media revision missing")?;
    let Some([media]) = revision["media"].as_array().map(Vec::as_slice) else {
        return Err(format!("expected one carousel image on the current revision: {revision}").into());
    };
    expect_field(media, "media_role", &json!("carousel"))?;
    expect_field(media, "sort_order", &json!(0))?;
    verify_png(admin, text(media, "file_asset_id")?, "product_image.png")?;
    if let Some(original) = original {
        changed(&original.product, &saved)?;
        if saved["current_revision_id"] == original.product["current_revision_id"] {
            return Err("product media update retained the old revision ID".into());
        }
    }
    Ok(())
}

fn verify_missing_command(body: &Value) -> Result<()> {
    error(body, "INVALID_REQUEST", None)?;
    let message = text(body, "errorMessage")?;
    if message.contains("缺少操作信息") {
        Ok(())
    } else {
        Err(format!("missing required multipart command: {message}").into())
    }
}

fn verify_png(admin: &Admin<'_>, asset: &str, filename: &str) -> Result<()> {
    let data = admin.get(&format!("/admin/file-assets/{asset}"))?;
    expect_field(&data, "file_name", &json!(filename))?;
    expect_field(&data, "content_type", &json!("image/png"))
}
