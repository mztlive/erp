use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Cursor, Write};

use application_core::AuditActor;
use chrono::{DateTime, FixedOffset};
use erp_core::common::time::BUSINESS_TZ_OFFSET_SECS;
use erp_read_models::sales_center::inquiry::InquiryReadService;
use rust_decimal::Decimal;
use rust_xlsxwriter::{FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};
use serde_json::{Value, json};
use tokio::task::spawn_blocking;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::imports::{required, version};
use super::workbook::{
    IMAGE_CELL_WIDTH, PRODUCT_ROW_HEIGHT, catalog_format, insert_product_image, text, write_row, xlsx,
};
use super::{BusinessTransfers, TransferKind, TransferResult};
use crate::{Error, Result};

pub(super) const HEADERS: [&str; 15] = [
    "主图",
    "商品名称",
    "规格",
    "SKU 编号",
    "供应商货号",
    "单位",
    "需求数量",
    "要求交付日",
    "交付要求",
    "配送要求",
    "含税单价（元）",
    "税率（%）",
    "可供数量",
    "运费（元）",
    "报价备注",
];
const QUOTE_WIDTHS: [u32; HEADERS.len()] =
    [IMAGE_CELL_WIDTH, 230, 175, 140, 160, 75, 110, 120, 215, 180, 130, 100, 110, 120, 215];

impl BusinessTransfers {
    pub(super) async fn quote_context(&self, input: &Value, actor: &AuditActor) -> Result<Value> {
        let detail = InquiryReadService::new(self.db.clone(), self.authorization.clone())
            .procurement_detail(actor, required(input, "inquiry_id")?, required(input, "task_id")?)
            .await?;
        let detail = serde_json::to_value(detail).map_err(json_error)?;
        let task = detail["work_items"]
            .as_array()
            .and_then(|a| a.iter().find(|t| t["id"] == input["task_id"]))
            .ok_or_else(crate::errors::messages::data_transfer::procurement_task_forbidden)?;
        if detail["version"].as_u64() != Some(version(input)?)
            || task["version"] != input["task_version"]
            || !["awaiting_procurement", "procurement_processing"]
                .contains(&detail["status"].as_str().unwrap_or_default())
        {
            return Err(crate::errors::messages::data_transfer::inquiry_procurement_changed());
        }
        Ok(detail)
    }
    pub(super) async fn quote_source(&self, input: &Value, actor: &AuditActor) -> Result<Value> {
        let detail = self.quote_context(input, actor).await?;
        let task = detail["work_items"]
            .as_array()
            .and_then(|a| a.iter().find(|t| t["id"] == input["task_id"]))
            .ok_or_else(crate::errors::messages::data_transfer::quote_source_procurement_task_forbidden)?;
        let ids = task["line_ids"]
            .as_array()
            .ok_or_else(crate::errors::messages::data_transfer::task_product_missing)?;
        let lines: Vec<_> = detail["draft"]["lines"]
            .as_array()
            .ok_or_else(crate::errors::messages::data_transfer::inquiry_product_missing)?
            .iter()
            .filter(|l| ids.contains(&l["line_id"]))
            .collect();
        if lines.is_empty() || lines.len() > 200 {
            return Err(crate::errors::messages::data_transfer::generate_product_invalid());
        }

        let mut products = Vec::new();
        let mut offerings = Vec::new();
        let mut seen = HashSet::new();
        for line in &lines {
            if !seen.insert(line["sku_id"].to_string()) {
                continue;
            }
            let product = self
                .export_page(
                    TransferKind::SupplierQuoteArchive,
                    &json!({"source":"products","sku_ids":line["sku_id"],"page":1,"page_size":100}),
                    actor,
                )
                .await?;
            products.extend(product["items"].as_array().cloned().unwrap_or_default());
            offerings.extend(
                self.collect(TransferKind::SupplierQuoteArchive, &json!({"sku_id":line["sku_id"]}), actor)
                    .await?,
            );
        }
        Ok(json!({"inquiry":detail,"lines":lines,"products":products,"offerings":offerings}))
    }
    pub(super) async fn quote_archive(&self, input: &Value, actor: &AuditActor) -> Result<TransferResult> {
        let source = self.quote_source(input, actor).await?;
        let products = source["products"]
            .as_array()
            .ok_or_else(crate::errors::messages::data_transfer::product_missing)?;
        let images = self.images(products).await?;
        let authorization = self.workbook_evidence("source", &source, products).await?;

        let input = input.clone();
        let bytes = spawn_blocking(move || archive(&source, &input, &images))
            .await
            .map_err(|_| crate::errors::messages::data_transfer::quote_archive_generate_failed())??;
        TransferResult::file("供应商报价表.zip".into(), "application/zip", bytes, authorization)
    }
}
fn archive(source: &Value, input: &Value, images: &HashMap<String, Vec<u8>>) -> Result<Vec<u8>> {
    let selected_lines = input["line_ids"]
        .as_array()
        .ok_or_else(crate::errors::messages::data_transfer::archive_selection_product_invalid)?;
    let selected_suppliers = input["supplier_ids"]
        .as_array()
        .ok_or_else(crate::errors::messages::data_transfer::archive_selection_supplier_invalid)?;
    if selected_suppliers.is_empty() || selected_suppliers.len() > 200 {
        return Err(crate::errors::messages::data_transfer::selection_supplier_invalid());
    }

    let groups = groups(source, selected_lines, selected_suppliers)?;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut size = 0;
    for (index, (supplier, (name, rows))) in groups.into_iter().enumerate() {
        let bytes = quote_book(&source["inquiry"], &supplier, &name, &rows, images)?;
        size += bytes.len();
        if size > 50 * 1024 * 1024 {
            return Err(crate::errors::messages::data_transfer::file_exceeded());
        }

        let name: String = name
            .chars()
            .map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c })
            .take(60)
            .collect();
        zip.start_file(format!("{}-{}报价表.xlsx", index + 1, name), SimpleFileOptions::default())
            .map_err(|_| crate::errors::messages::data_transfer::archive_file_generate_failed())?;
        zip.write_all(&bytes).map_err(|_| crate::errors::messages::data_transfer::file_write_failed())?;
    }
    Ok(zip
        .finish()
        .map_err(|_| crate::errors::messages::data_transfer::archive_file_generate_failed())?
        .into_inner())
}
pub(super) fn date(value: &Value) -> String {
    value
        .as_i64()
        .and_then(|t| DateTime::from_timestamp(t, 0))
        .and_then(|t| {
            FixedOffset::east_opt(BUSINESS_TZ_OFFSET_SECS)
                .map(|offset| t.with_timezone(&offset).format("%Y-%m-%d").to_string())
        })
        .unwrap_or_default()
}
fn quote_book(
    inquiry: &Value,
    supplier: &str,
    name: &str,
    rows: &[Value],
    images: &HashMap<String, Vec<u8>>,
) -> Result<Vec<u8>> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    configure_quote_sheet(sheet, name, &text(inquiry, "inquiry_no")).map_err(xlsx)?;
    quote_rows(sheet, rows, images)?;

    let meta = book.add_worksheet();
    meta.set_name("回导信息").map_err(xlsx)?.set_very_hidden(true);
    for (i, value) in [
        "supplier-inquiry-quote-v4".into(),
        text(inquiry, "id"),
        inquiry["requirement_version"].to_string(),
        (inquiry["feedback_round"].as_u64().unwrap_or_default() + 1).to_string(),
        supplier.into(),
        name.into(),
    ]
    .iter()
    .enumerate()
    {
        meta.write_string(i as u32, 0, value).map_err(xlsx)?;
    }

    delivery(&mut book, rows)?;
    book.save_to_buffer().map_err(xlsx)
}

fn configure_quote_sheet(
    sheet: &mut Worksheet,
    supplier: &str,
    inquiry_no: &str,
) -> std::result::Result<(), XlsxError> {
    sheet.set_name("报价表")?.set_screen_gridlines(false);
    sheet.set_freeze_panes(4, 2)?.set_column_hidden(15)?;

    let title = catalog_format().set_font_size(18).set_bold();
    let note = catalog_format().set_font_color("475569");
    let header = catalog_format().set_bold().set_font_color("FFFFFF").set_background_color("334E68");
    sheet
        .set_row_height(0, 34)?
        .set_row_height(1, 24)?
        .set_row_height(2, 27)?
        .set_row_height(3, 30)?
        .merge_range(0, 0, 0, 14, &format!("{supplier}报价表"), &title)?
        .merge_range(1, 0, 1, 14, &format!("询价：{inquiry_no}，请按原需求填写"), &note)?
        .merge_range(
            2,
            0,
            2,
            14,
            "请填写黄色区域。已含运费填 0。不能供货时，可供数量填 0，并在报价备注中说明原因。",
            &note,
        )?;

    for (col, (label, width)) in (0u16..).zip(HEADERS.into_iter().zip(QUOTE_WIDTHS)) {
        sheet.set_column_width_pixels(col, width)?.write_string_with_format(3, col, label, &header)?;
    }
    Ok(())
}

fn delivery(book: &mut Workbook, rows: &[Value]) -> Result<()> {
    let sheet = book.add_worksheet();
    sheet.set_name("配送需求").map_err(xlsx)?;
    write_row(
        sheet,
        0,
        &[
            "询价项次",
            "SKU 编号",
            "商品名称",
            "规格",
            "配送地区",
            "地址数量",
            "配送数量",
            "单位",
            "要求交付日",
            "交付要求",
        ]
        .map(str::to_owned),
    )
    .map_err(xlsx)?;
    let mut row_index = 1;
    for (i, row) in rows.iter().enumerate() {
        let l = &row["line"];
        let regions = regions(l)?;
        for (_, (region, count, quantity)) in regions {
            write_row(
                sheet,
                row_index,
                &[
                    (i + 1).to_string(),
                    text(l, "sku_code"),
                    text(l, "product_name"),
                    text(l, "specification"),
                    region,
                    count.to_string(),
                    quantity.normalize().to_string(),
                    text(&row["product"], "base_unit_name"),
                    date(&l["delivery_due_at"]),
                    text(l, "delivery_terms"),
                ],
            )
            .map_err(xlsx)?;
            row_index += 1;
        }
    }
    Ok(())
}

fn json_error(_: serde_json::Error) -> Error {
    crate::errors::messages::data_transfer::task_result_unavailable()
}

fn quote_rows(sheet: &mut Worksheet, rows: &[Value], images: &HashMap<String, Vec<u8>>) -> Result<()> {
    let product_format =
        catalog_format().set_border_bottom(FormatBorder::Hair).set_border_bottom_color("E2E8F0");
    let picture_format = product_format.clone().set_align(FormatAlign::Center).set_font_color("64748B");
    let input_format = product_format
        .clone()
        .set_background_color("FFF2CC")
        .set_border(FormatBorder::Thin)
        .set_border_color("E4D7AB");

    for (i, row) in rows.iter().enumerate() {
        let l = &row["line"];
        let p = &row["product"];
        let image = p["main_image_asset_id"].as_str().and_then(|id| images.get(id));
        let mut values = vec![
            if image.is_some() { "" } else { "暂无图片" }.into(),
            text(l, "product_name"),
            text(l, "specification"),
            text(l, "sku_code"),
            text(row, "codes"),
            text(p, "base_unit_name"),
            text(l, "quantity"),
            date(&l["delivery_due_at"]),
            text(l, "delivery_terms"),
            format!("第 {} 项，详见配送需求", i + 1),
        ];
        values.extend(std::iter::repeat_n(String::new(), HEADERS.len() - 10));
        values.push(json!({"lineId":l["line_id"],"skuId":l["sku_id"]}).to_string());

        let n = u32::try_from(i + 4)
            .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
        sheet.set_row_height_pixels(n, PRODUCT_ROW_HEIGHT).map_err(xlsx)?;
        for (col, value) in (0u16..).zip(values) {
            let format = match col {
                0 => &picture_format,
                10..=14 => &input_format,
                _ => &product_format,
            };
            sheet.write_string_with_format(n, col, value, format).map_err(xlsx)?;
        }
        if let Some(bytes) = image {
            insert_product_image(sheet, n, bytes)?;
        }
    }
    Ok(())
}

fn regions(l: &Value) -> Result<BTreeMap<String, (String, u32, Decimal)>> {
    let mut regions: BTreeMap<String, (String, u32, Decimal)> = BTreeMap::new();
    for allocation in l["allocations"].as_array().into_iter().flatten() {
        let name = text(allocation, "region_name");
        let key = format!("{}:{name}", text(allocation, "region_code"));
        let group = regions.entry(key).or_insert((name, 0, Decimal::ZERO));
        group.1 += 1;
        let quantity: Decimal = required(allocation, "quantity")?
            .parse()
            .map_err(|_| crate::errors::messages::data_transfer::quantity_invalid())?;
        group.2 = group
            .2
            .checked_add(quantity)
            .ok_or_else(crate::errors::messages::data_transfer::quantity_overflow)?;
    }
    Ok(regions)
}

fn groups(
    source: &Value,
    selected_lines: &[Value],
    selected_suppliers: &[Value],
) -> Result<BTreeMap<String, (String, Vec<Value>)>> {
    let mut groups: BTreeMap<String, (String, Vec<Value>)> = BTreeMap::new();
    for line in
        source["lines"].as_array().into_iter().flatten().filter(|l| selected_lines.contains(&l["line_id"]))
    {
        let product = source["products"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["sku_id"] == line["sku_id"])
            .ok_or_else(crate::errors::messages::data_transfer::product_conflict)?;

        for offering in source["offerings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| o["sku_id"] == line["sku_id"] && selected_suppliers.contains(&o["supplier_id"]))
        {
            let id = required(offering, "supplier_id")?;
            let name = required(offering, "supplier_name")?;
            let group = groups.entry(id.into()).or_insert_with(|| (name.into(), Vec::new()));
            if group.1.iter().any(|r| r["line"]["line_id"] == line["line_id"]) {
                continue;
            }

            let codes = source["offerings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|o| o["supplier_id"] == offering["supplier_id"] && o["sku_id"] == line["sku_id"])
                .filter_map(|o| o["supplier_sku_code"].as_str())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join("、");
            if product["base_unit_code"] != line["unit_code"] {
                return Err(crate::errors::messages::data_transfer::product_unit_changed());
            }
            group.1.push(json!({"line":line,"product":product,"codes":codes}));
        }
    }

    check_coverage(&groups, selected_lines, selected_suppliers)?;
    Ok(groups)
}

fn check_coverage(
    groups: &BTreeMap<String, (String, Vec<Value>)>,
    selected_lines: &[Value],
    selected_suppliers: &[Value],
) -> Result<()> {
    let covered: HashSet<_> =
        groups.values().flat_map(|(_, rows)| rows.iter().map(|r| r["line"]["line_id"].to_string())).collect();
    if selected_lines.is_empty()
        || covered.len() != selected_lines.len()
        || selected_lines.iter().any(|id| !covered.contains(&id.to_string()))
    {
        return Err(crate::errors::messages::data_transfer::product_changed());
    }
    if groups.len() != selected_suppliers.len() {
        return Err(crate::errors::messages::data_transfer::supplier_changed());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use image::{DynamicImage, ImageFormat};
    use zip::ZipArchive;

    use super::super::quote_import::parse_files;
    use super::*;
    use crate::sales_inquiry_import::parse::quote_sheets;

    #[test]
    fn quote_images_show_placeholders_only_on_rows_without_images() {
        let mut png = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(152, 76).write_to(&mut png, ImageFormat::Png).unwrap();
        let rows = [
            json!({"line":{"product_name":"有图商品"},"product":{"main_image_asset_id":"image"}}),
            json!({"line":{"product_name":"无图商品"},"product":{}}),
        ];
        let bytes = quote_book(
            &json!({}),
            "S1",
            "供货商",
            &rows,
            &HashMap::from([("image".into(), png.into_inner())]),
        )
        .unwrap();

        let sheets = quote_sheets(&bytes).unwrap();
        let products = &sheets["报价表"][4..];
        assert_eq!(products[0].cells[0].value, "");
        assert_eq!(products[1].cells[0].value, "暂无图片");

        let mut workbook = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut drawing = String::new();
        workbook.by_name("xl/drawings/drawing1.xml").unwrap().read_to_string(&mut drawing).unwrap();
        assert_eq!(drawing.matches("<xdr:pic>").count(), 1);
        assert!(drawing.contains("<xdr:row>4</xdr:row>"));
    }

    #[test]
    fn export_dates_use_business_timezone() {
        assert_eq!(date(&json!(1792598400)), "2026-10-22");
    }
    #[test]
    fn quote_archive_roundtrips_and_never_contains_recipient_details() {
        let source = json!({"inquiry":{"id":"inquiry","inquiry_no":"IQ1","version":3,"requirement_version":2,"feedback_round":0,"customer_name":"SECRET_CUSTOMER"},"lines":[{"line_id":"L1","sku_id":"SKU1","sku_code":"001","product_name":"茶礼","specification":"盒装","quantity":"2","quantity_scale":0,"unit_code":"BOX","delivery_due_at":1792627200,"delivery_terms":"包邮","allocations":[{"region_code":"110101","region_name":"北京东城","quantity":"2","recipient":"SECRET_RECIPIENT","phone":"SECRET_PHONE","address":"SECRET_ADDRESS"}]}],"products":[{"sku_id":"SKU1","base_unit_code":"BOX","base_unit_name":"盒"}],"offerings":[{"id":"O1","sku_id":"SKU1","supplier_id":"S1","supplier_name":"供货商","supplier_sku_code":"SUP1","status":"ACTIVE"}]});
        let bytes =
            archive(&source, &json!({"line_ids":["L1"],"supplier_ids":["S1"]}), &HashMap::new()).unwrap();
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(zip.len(), 1);
        let mut xlsx = Vec::new();
        zip.by_index(0).unwrap().read_to_end(&mut xlsx).unwrap();

        let result = parse_files(
            &[json!({"file_name":"报价.xlsx","content_base64":STANDARD.encode(&xlsx)})],
            &source,
            &json!([]),
        )
        .unwrap();
        assert_eq!(result["issues"], json!([]));
        assert_eq!(result["skipped"], 1);

        let mut workbook = ZipArchive::new(Cursor::new(xlsx)).unwrap();
        for i in 0..workbook.len() {
            let mut text = String::new();
            let mut file = workbook.by_index(i).unwrap();
            if file.name().ends_with(".xml") {
                file.read_to_string(&mut text).unwrap();
                assert!(!text.contains("SECRET_"));
            }
        }
    }
}
