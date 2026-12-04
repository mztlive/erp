mod style;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Cursor, Write};

use application_core::AuditActor;
use chrono::{DateTime, FixedOffset};
use erp_core::common::time::BUSINESS_TZ_OFFSET_SECS;
use erp_read_models::sales_center::inquiry::InquiryReadService;
use rust_decimal::Decimal;
use rust_xlsxwriter::{DocProperties, IgnoreError, Workbook, Worksheet, XlsxError};
use serde_json::{Value, json};
use style::{
    DELIVERY_TAB_COLOR, NAVY_DARK, adaptive_width, configure_print_layout, delivery_data_format,
    delivery_empty_format, exact_excel_number, header_demand_format, header_quote_format, meta_guide_format,
    quantity_num_format, quote_data_format, quote_input_num_format, row_height_px, section_demand_format,
    section_quote_format, title_format,
};
use tokio::task::spawn_blocking;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::imports::{required, version};
use super::workbook::{IMAGE_CELL_WIDTH, PRODUCT_ROW_HEIGHT, insert_product_image_in_row, text, xlsx};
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
const DELIVERY_HEADERS: [&str; 10] = [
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
];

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
    book.set_properties(
        &DocProperties::new()
            .set_title(format!("{name}报价表"))
            .set_subject("supplier-inquiry-quote-v4")
            .set_author("采购询价"),
    );

    let row_regions: Vec<_> = rows.iter().map(|row| regions(&row["line"])).collect::<Result<_>>()?;
    let widths = quote_widths(rows, &row_regions);

    let sheet = book.add_worksheet();
    configure_quote_sheet(sheet, inquiry, name, rows.len(), &widths).map_err(xlsx)?;
    quote_rows(sheet, rows, &row_regions, &widths, images)?;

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

    delivery(&mut book, inquiry, name, rows, &row_regions)?;
    book.save_to_buffer().map_err(xlsx)
}

fn quote_delivery_summary(index: usize, region_map: &BTreeMap<String, (String, u32, Decimal)>) -> String {
    if region_map.is_empty() {
        return "按交付要求".into();
    }
    let address_count: u32 = region_map.values().map(|(_, count, _)| *count).sum();
    format!("第 {} 项（{} 地区 / {} 地址）\n详见「配送需求」", index + 1, region_map.len(), address_count)
}

fn quote_widths(
    rows: &[Value],
    row_regions: &[BTreeMap<String, (String, u32, Decimal)>],
) -> [u32; HEADERS.len()] {
    let collect = |extract: &dyn Fn(usize, &Value) -> String| -> Vec<String> {
        rows.iter().enumerate().map(|(i, row)| extract(i, row)).collect()
    };
    let names = collect(&|_, row| text(&row["line"], "product_name"));
    let specs = collect(&|_, row| text(&row["line"], "specification"));
    let skus = collect(&|_, row| text(&row["line"], "sku_code"));
    let codes = collect(&|_, row| text(row, "codes"));
    let units = collect(&|_, row| text(&row["product"], "base_unit_name"));
    let quantities = collect(&|_, row| text(&row["line"], "quantity"));
    let terms = collect(&|_, row| text(&row["line"], "delivery_terms"));
    let summaries: Vec<String> =
        row_regions.iter().enumerate().map(|(i, map)| quote_delivery_summary(i, map)).collect();

    [
        IMAGE_CELL_WIDTH,
        adaptive_width(HEADERS[1], &names, 220, 300),
        adaptive_width(HEADERS[2], &specs, 90, 200),
        adaptive_width(HEADERS[3], &skus, 150, 230),
        adaptive_width(HEADERS[4], &codes, 116, 190),
        adaptive_width(HEADERS[5], &units, 72, 96),
        adaptive_width(HEADERS[6], &quantities, 96, 130),
        118,
        adaptive_width(HEADERS[8], &terms, 104, 240),
        adaptive_width(HEADERS[9], &summaries, 185, 235),
        136,
        100,
        100,
        116,
        220,
    ]
}

fn quote_meta_guide(inquiry: &Value, item_count: usize) -> String {
    let mut parts = Vec::new();
    let inquiry_no = text(inquiry, "inquiry_no");
    if !inquiry_no.is_empty() {
        parts.push(format!("询价单号：{inquiry_no}"));
    }
    if let Some(version) = inquiry["requirement_version"].as_u64().filter(|&v| v > 0) {
        parts.push(format!("需求版本：V{version}"));
    }
    let deadline = date(&inquiry["deadline_at"]);
    if !deadline.is_empty() {
        parts.push(format!("报价截止：{deadline}"));
    }
    parts.push(format!("共 {item_count} 项商品"));

    let meta_line = parts.join("    |    ");
    let guide_line = "填写说明：请填写右侧黄色区域；税率填百分数（如 13）；已含运费填 0；不能供货时可供数量填 0 并在报价备注说明原因。";
    format!("{meta_line}\n{guide_line}")
}

fn configure_quote_sheet(
    sheet: &mut Worksheet,
    inquiry: &Value,
    supplier: &str,
    item_count: usize,
    widths: &[u32; HEADERS.len()],
) -> std::result::Result<(), XlsxError> {
    sheet.set_name("报价表")?.set_screen_gridlines(false).set_tab_color(NAVY_DARK);
    sheet.set_freeze_panes(4, 2)?.set_column_hidden(15)?;
    configure_print_layout(sheet, 2, 3)?;

    let title_fmt = title_format();
    let meta_fmt = meta_guide_format();
    let sec_left = section_demand_format(true, false);
    let sec_mid = section_demand_format(false, true);
    let sec_quote = section_quote_format();

    sheet
        .set_row_height(0, 36.0)?
        .set_row_height(1, 38.0)?
        .set_row_height(2, 24.0)?
        .set_row_height(3, 30.0)?
        .merge_range(0, 0, 0, 14, &format!("{supplier}报价表"), &title_fmt)?
        .merge_range(1, 0, 1, 14, &quote_meta_guide(inquiry, item_count), &meta_fmt)?
        .merge_range(2, 0, 2, 1, "商品信息", &sec_left)?
        .merge_range(2, 2, 2, 9, "采购需求（原需求信息，请勿修改）", &sec_mid)?
        .merge_range(2, 10, 2, 14, "供应商报价填写区（请填写以下 5 列）", &sec_quote)?;

    let quote_header_fmt = header_quote_format();
    for (col, (label, width)) in (0u16..).zip(HEADERS.into_iter().zip(widths.iter().copied())) {
        let header_fmt =
            if col < 10 { header_demand_format(col == 0, col == 9) } else { quote_header_fmt.clone() };
        sheet.set_column_width_pixels(col, width)?.write_string_with_format(3, col, label, &header_fmt)?;
    }
    Ok(())
}

struct DeliveryEntry {
    item_index: usize,
    item_no: u32,
    sku_code: String,
    product_name: String,
    specification: String,
    region: String,
    address_count: u32,
    quantity_raw: String,
    unit: String,
    due_date: String,
    delivery_terms: String,
}

fn delivery_meta_guide(
    inquiry: &Value,
    items_with_regions: usize,
    region_rows: usize,
    address_count: u32,
) -> String {
    let mut parts = Vec::new();
    let inquiry_no = text(inquiry, "inquiry_no");
    if !inquiry_no.is_empty() {
        parts.push(format!("询价单号：{inquiry_no}"));
    }
    if let Some(version) = inquiry["requirement_version"].as_u64().filter(|&v| v > 0) {
        parts.push(format!("需求版本：V{version}"));
    }
    if region_rows > 0 {
        parts.push(format!(
            "涉及 {items_with_regions} 项商品 / {region_rows} 条区域分布 / 共 {address_count} 个收货地址"
        ));
    } else {
        parts.push("未拆分具体配送地区".into());
    }

    let meta_line = parts.join("    |    ");
    let guide_line = "查看说明：「询价项次」与「报价表」配送要求列一一对应，配送数量按原需求汇总展示，运费口径请结合「报价表」填写。";
    format!("{meta_line}\n{guide_line}")
}

fn delivery(
    book: &mut Workbook,
    inquiry: &Value,
    supplier: &str,
    rows: &[Value],
    row_regions: &[BTreeMap<String, (String, u32, Decimal)>],
) -> Result<()> {
    let mut entries = Vec::new();
    let mut items_with_regions = 0usize;
    let mut total_addresses = 0u32;

    for (i, (row, region_map)) in rows.iter().zip(row_regions.iter()).enumerate() {
        if region_map.is_empty() {
            continue;
        }
        items_with_regions += 1;
        let l = &row["line"];
        let sku_code = text(l, "sku_code");
        let product_name = text(l, "product_name");
        let specification = text(l, "specification");
        let unit = text(&row["product"], "base_unit_name");
        let due_date = date(&l["delivery_due_at"]);
        let delivery_terms = text(l, "delivery_terms");
        let item_no = u32::try_from(i + 1)
            .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;

        for (region, count, quantity) in region_map.values() {
            total_addresses = total_addresses.saturating_add(*count);
            entries.push(DeliveryEntry {
                item_index: i,
                item_no,
                sku_code: sku_code.clone(),
                product_name: product_name.clone(),
                specification: specification.clone(),
                region: region.clone(),
                address_count: *count,
                quantity_raw: quantity.normalize().to_string(),
                unit: unit.clone(),
                due_date: due_date.clone(),
                delivery_terms: delivery_terms.clone(),
            });
        }
    }

    let skus: Vec<String> = entries.iter().map(|e| e.sku_code.clone()).collect();
    let names: Vec<String> = entries.iter().map(|e| e.product_name.clone()).collect();
    let specs: Vec<String> = entries.iter().map(|e| e.specification.clone()).collect();
    let regions_col: Vec<String> = entries.iter().map(|e| e.region.clone()).collect();
    let terms: Vec<String> = entries.iter().map(|e| e.delivery_terms.clone()).collect();
    let widths = [
        86,
        adaptive_width(DELIVERY_HEADERS[1], &skus, 155, 230),
        adaptive_width(DELIVERY_HEADERS[2], &names, 220, 300),
        adaptive_width(DELIVERY_HEADERS[3], &specs, 90, 200),
        adaptive_width(DELIVERY_HEADERS[4], &regions_col, 180, 290),
        94,
        100,
        72,
        118,
        adaptive_width(DELIVERY_HEADERS[9], &terms, 110, 260),
    ];

    let sheet = book.add_worksheet();
    sheet.set_name("配送需求").map_err(xlsx)?.set_screen_gridlines(false).set_tab_color(DELIVERY_TAB_COLOR);
    sheet.set_freeze_panes(3, 3).map_err(xlsx)?;
    configure_print_layout(sheet, 2, 2).map_err(xlsx)?;

    let title_fmt = title_format();
    let meta_fmt = meta_guide_format();
    sheet
        .set_row_height(0, 36.0)
        .map_err(xlsx)?
        .set_row_height(1, 38.0)
        .map_err(xlsx)?
        .set_row_height(2, 30.0)
        .map_err(xlsx)?
        .merge_range(0, 0, 0, 9, &format!("{supplier} · 配送需求明细"), &title_fmt)
        .map_err(xlsx)?
        .merge_range(
            1,
            0,
            1,
            9,
            &delivery_meta_guide(inquiry, items_with_regions, entries.len(), total_addresses),
            &meta_fmt,
        )
        .map_err(xlsx)?;

    for (col, (label, width)) in (0u16..).zip(DELIVERY_HEADERS.into_iter().zip(widths.iter().copied())) {
        sheet
            .set_column_width_pixels(col, width)
            .map_err(xlsx)?
            .write_string_with_format(2, col, label, &header_demand_format(col == 0, false))
            .map_err(xlsx)?;
    }

    if entries.is_empty() {
        sheet
            .set_row_height(3, 40.0)
            .map_err(xlsx)?
            .merge_range(
                3,
                0,
                3,
                9,
                "本次询价未拆分具体配送地区，请按「报价表」中的交付要求执行。",
                &delivery_empty_format(),
            )
            .map_err(xlsx)?;
        return Ok(());
    }

    let last_idx = entries.len() - 1;
    for (idx, entry) in entries.iter().enumerate() {
        let r = u32::try_from(idx + 3)
            .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
        let is_alt_group = entry.item_index % 2 == 1;
        let is_group_start = idx > 0 && entries[idx - 1].item_index != entry.item_index;
        let is_last_row = idx == last_idx;

        let height = row_height_px(
            &[
                &entry.sku_code,
                &entry.product_name,
                &entry.specification,
                &entry.region,
                &entry.delivery_terms,
            ],
            &[widths[1], widths[2], widths[3], widths[4], widths[9]],
            30,
            20,
            12,
            240,
        );
        sheet.set_row_height_pixels(r, height).map_err(xlsx)?;

        sheet
            .write_number_with_format(
                r,
                0,
                f64::from(entry.item_no),
                &delivery_data_format(0, is_alt_group, is_group_start, is_last_row, Some("0")),
            )
            .map_err(xlsx)?;
        for (col, value) in [
            (1u16, entry.sku_code.as_str()),
            (2, entry.product_name.as_str()),
            (3, entry.specification.as_str()),
            (4, entry.region.as_str()),
            (7, entry.unit.as_str()),
            (8, entry.due_date.as_str()),
            (9, entry.delivery_terms.as_str()),
        ] {
            sheet
                .write_string_with_format(
                    r,
                    col,
                    value,
                    &delivery_data_format(usize::from(col), is_alt_group, is_group_start, is_last_row, None),
                )
                .map_err(xlsx)?;
        }
        sheet
            .write_number_with_format(
                r,
                5,
                f64::from(entry.address_count),
                &delivery_data_format(5, is_alt_group, is_group_start, is_last_row, Some("#,##0")),
            )
            .map_err(xlsx)?;
        if let Some((num, scale)) = exact_excel_number(&entry.quantity_raw) {
            sheet
                .write_number_with_format(
                    r,
                    6,
                    num,
                    &delivery_data_format(
                        6,
                        is_alt_group,
                        is_group_start,
                        is_last_row,
                        Some(quantity_num_format(scale)),
                    ),
                )
                .map_err(xlsx)?;
        } else {
            sheet
                .write_string_with_format(
                    r,
                    6,
                    &entry.quantity_raw,
                    &delivery_data_format(6, is_alt_group, is_group_start, is_last_row, None),
                )
                .map_err(xlsx)?;
            if !entry.quantity_raw.is_empty() {
                sheet.ignore_error(r, 6, IgnoreError::NumberStoredAsText).map_err(xlsx)?;
            }
        }
    }

    let last_row = u32::try_from(entries.len() + 2)
        .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
    sheet.autofilter(2, 0, last_row, 9).map_err(xlsx)?;
    sheet.ignore_error_range(3, 1, last_row, 1, IgnoreError::NumberStoredAsText).map_err(xlsx)?;
    Ok(())
}

fn json_error(_: serde_json::Error) -> Error {
    crate::errors::messages::data_transfer::task_result_unavailable()
}

fn quote_rows(
    sheet: &mut Worksheet,
    rows: &[Value],
    row_regions: &[BTreeMap<String, (String, u32, Decimal)>],
    widths: &[u32; HEADERS.len()],
    images: &HashMap<String, Vec<u8>>,
) -> Result<()> {
    let last_idx = rows.len().saturating_sub(1);
    for (i, row) in rows.iter().enumerate() {
        let l = &row["line"];
        let p = &row["product"];
        let is_alt = i % 2 == 1;
        let is_last = i == last_idx;
        let image = p["main_image_asset_id"].as_str().and_then(|id| images.get(id));

        let product_name = text(l, "product_name");
        let spec = text(l, "specification");
        let sku_code = text(l, "sku_code");
        let codes = text(row, "codes");
        let unit = text(p, "base_unit_name");
        let quantity_raw = text(l, "quantity");
        let quantity_scale = l["quantity_scale"].as_u64().and_then(|v| u32::try_from(v).ok());
        let due_date = date(&l["delivery_due_at"]);
        let delivery_terms = text(l, "delivery_terms");
        let delivery_summary = quote_delivery_summary(i, &row_regions[i]);

        let row_height = row_height_px(
            &[&product_name, &spec, &sku_code, &codes, &delivery_terms, &delivery_summary],
            &[widths[1], widths[2], widths[3], widths[4], widths[8], widths[9]],
            PRODUCT_ROW_HEIGHT,
            20,
            20,
            400,
        );
        let n = u32::try_from(i + 4)
            .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
        sheet.set_row_height_pixels(n, row_height).map_err(xlsx)?;

        let pic_fmt = quote_data_format(0, is_alt, is_last, None);
        if let Some(bytes) = image {
            sheet.write_blank(n, 0, &pic_fmt).map_err(xlsx)?;
            insert_product_image_in_row(sheet, n, row_height, bytes)?;
        } else {
            sheet.write_string_with_format(n, 0, "暂无图片", &pic_fmt).map_err(xlsx)?;
        }

        for (col, value) in [
            (1u16, product_name.as_str()),
            (2, spec.as_str()),
            (3, sku_code.as_str()),
            (4, codes.as_str()),
            (5, unit.as_str()),
            (7, due_date.as_str()),
            (8, delivery_terms.as_str()),
            (9, delivery_summary.as_str()),
        ] {
            sheet
                .write_string_with_format(
                    n,
                    col,
                    value,
                    &quote_data_format(usize::from(col), is_alt, is_last, None),
                )
                .map_err(xlsx)?;
        }

        if let Some((num, scale)) = exact_excel_number(&quantity_raw) {
            sheet
                .write_number_with_format(
                    n,
                    6,
                    num,
                    &quote_data_format(6, is_alt, is_last, Some(quantity_num_format(scale))),
                )
                .map_err(xlsx)?;
        } else {
            sheet
                .write_string_with_format(n, 6, &quantity_raw, &quote_data_format(6, is_alt, is_last, None))
                .map_err(xlsx)?;
            if !quantity_raw.is_empty() {
                sheet.ignore_error(n, 6, IgnoreError::NumberStoredAsText).map_err(xlsx)?;
            }
        }

        for col in 10..15u16 {
            let num_fmt = quote_input_num_format(usize::from(col), quantity_scale);
            sheet
                .write_blank(n, col, &quote_data_format(usize::from(col), is_alt, is_last, Some(num_fmt)))
                .map_err(xlsx)?;
        }
        sheet
            .write_string(n, 15, json!({"lineId": l["line_id"], "skuId": l["sku_id"]}).to_string())
            .map_err(xlsx)?;
    }

    if !rows.is_empty() {
        let last_row = u32::try_from(rows.len() + 3)
            .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
        sheet.ignore_error_range(4, 3, last_row, 4, IgnoreError::NumberStoredAsText).map_err(xlsx)?;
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
            if file.name().unwrap().ends_with(".xml") {
                file.read_to_string(&mut text).unwrap();
                assert!(!text.contains("SECRET_"));
            }
        }
    }

    fn workbook_xml(bytes: &[u8], path: &str) -> String {
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        zip.by_name(path).unwrap().read_to_string(&mut text).unwrap();
        text
    }

    fn rewrite_sheet1_xml(bytes: &[u8], mut transform: impl FnMut(String) -> String) -> Vec<u8> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).unwrap();
            let name = file.name().unwrap().into_owned();
            let mut content = Vec::new();
            file.read_to_end(&mut content).unwrap();
            if name == "xl/worksheets/sheet1.xml" {
                let xml = String::from_utf8(content).unwrap();
                content = transform(xml).into_bytes();
            }
            writer.start_file(name, SimpleFileOptions::default()).unwrap();
            writer.write_all(&content).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn styled_quote_workbook_has_clean_layout_numeric_cells_and_no_formulas() {
        let inquiry = json!({
            "id": "inq-1",
            "inquiry_no": "IQ202612020001",
            "requirement_version": 3,
            "feedback_round": 0,
            "deadline_at": 1796200000
        });
        let source = json!({
            "inquiry": inquiry,
            "lines": [
                {
                    "line_id": "L1",
                    "sku_id": "SKU1",
                    "sku_code": "00123456",
                    "product_name": "九阳绞肉机 1.8L",
                    "specification": "不锈钢杯",
                    "quantity": "10",
                    "quantity_scale": 0,
                    "unit_code": "PCS",
                    "delivery_due_at": 1798675200,
                    "delivery_terms": "包邮含税",
                    "allocations": [
                        {"region_code": "440103", "region_name": "广东省广州市荔湾区", "quantity": "4"},
                        {"region_code": "440104", "region_name": "广东省广州市越秀区", "quantity": "6"}
                    ]
                },
                {
                    "line_id": "L2",
                    "sku_id": "SKU2",
                    "sku_code": "00998877",
                    "product_name": "定制茶礼盒",
                    "specification": "双罐装",
                    "quantity": "2.5",
                    "quantity_scale": 2,
                    "unit_code": "BOX",
                    "delivery_due_at": 1798675200,
                    "delivery_terms": "送货上门",
                    "allocations": [
                        {"region_code": "440305", "region_name": "广东省深圳市南山区", "quantity": "2.5"}
                    ]
                }
            ],
            "products": [
                {"sku_id": "SKU1", "base_unit_code": "PCS", "base_unit_name": "件"},
                {"sku_id": "SKU2", "base_unit_code": "BOX", "base_unit_name": "盒"}
            ],
            "offerings": [
                {"id": "O1", "sku_id": "SKU1", "supplier_id": "S1", "supplier_name": "广州首映礼贸易有限责任公司", "supplier_sku_code": "6922208443271", "status": "ACTIVE"},
                {"id": "O2", "sku_id": "SKU2", "supplier_id": "S1", "supplier_name": "广州首映礼贸易有限责任公司", "supplier_sku_code": "SUP-002", "status": "ACTIVE"}
            ]
        });
        let zip_bytes =
            archive(&source, &json!({"line_ids":["L1","L2"],"supplier_ids":["S1"]}), &HashMap::new())
                .unwrap();
        let mut zip = ZipArchive::new(Cursor::new(zip_bytes)).unwrap();
        let mut xlsx = Vec::new();
        zip.by_index(0).unwrap().read_to_end(&mut xlsx).unwrap();

        let sheets = quote_sheets(&xlsx).unwrap();
        assert_eq!(sheets["报价表"].len(), 6);
        assert_eq!(sheets["配送需求"].len(), 6);
        assert_eq!(
            sheets["报价表"][3].cells[0..15].iter().map(|c| c.value.as_str()).collect::<Vec<_>>(),
            HEADERS
        );

        let sheet1 = workbook_xml(&xlsx, "xl/worksheets/sheet1.xml");
        assert!(sheet1.contains("<tabColor"));
        assert!(sheet1.contains(r#"ySplit="4""#) && sheet1.contains(r#"xSplit="2""#));
        assert!(sheet1.contains(r#"ref="A3:B3""#));
        assert!(sheet1.contains(r#"ref="C3:J3""#));
        assert!(sheet1.contains(r#"ref="K3:O3""#));
        assert!(sheet1.contains(r#"r="G5""#) && sheet1.contains(">10<"));
        assert!(sheet1.contains(r#"r="G6""#) && sheet1.contains(">2.5<"));
        assert!(sheet1.contains(r#"numberStoredAsText="1""#));
        assert!(!sheet1.contains("<autoFilter"));
        assert!(!sheet1.contains("<f>") && !sheet1.contains("<f ") && !sheet1.contains("<hyperlink"));

        let sheet3 = workbook_xml(&xlsx, "xl/worksheets/sheet3.xml");
        assert!(sheet3.contains("<tabColor"));
        assert!(sheet3.contains(r#"ySplit="3""#) && sheet3.contains(r#"xSplit="3""#));
        assert!(sheet3.contains("<autoFilter"));
        assert!(sheet3.contains(r#"numberStoredAsText="1""#));
        assert!(sheet3.contains(r#"r="A4""#) && sheet3.contains(">1<"));
        assert!(sheet3.contains(r#"r="F4""#) && sheet3.contains(">1<"));
        assert!(sheet3.contains(r#"r="G4""#) && sheet3.contains(">4<"));
        assert!(sheet3.contains(r#"r="G6""#) && sheet3.contains(">2.5<"));
        assert!(!sheet3.contains("<f>") && !sheet3.contains("<f ") && !sheet3.contains("<hyperlink"));
    }

    #[test]
    fn filled_styled_quote_workbook_roundtrips_through_import_parser() {
        let source = json!({
            "inquiry": {"id": "I1", "inquiry_no": "IQ1", "version": 1, "requirement_version": 2, "feedback_round": 0},
            "lines": [{
                "line_id": "L1",
                "sku_id": "SKU1",
                "sku_code": "001",
                "product_name": "商品",
                "specification": "标准版",
                "quantity": "10",
                "quantity_scale": 0,
                "unit_code": "BOX",
                "delivery_due_at": 1792627200,
                "delivery_terms": "按期交付",
                "allocations": [{"region_code": "440100", "region_name": "广东省广州市", "quantity": "10"}]
            }],
            "products": [{"sku_id": "SKU1", "base_unit_code": "BOX", "base_unit_name": "盒"}],
            "offerings": [{"id": "O1", "sku_id": "SKU1", "supplier_id": "S1", "supplier_name": "供应商", "supplier_sku_code": "SUP1", "status": "ACTIVE"}]
        });

        let zip_bytes =
            archive(&source, &json!({"line_ids":["L1"],"supplier_ids":["S1"]}), &HashMap::new()).unwrap();
        let mut zip = ZipArchive::new(Cursor::new(zip_bytes)).unwrap();
        let mut xlsx = Vec::new();
        zip.by_index(0).unwrap().read_to_end(&mut xlsx).unwrap();

        let filled = rewrite_sheet1_xml(&xlsx, |mut xml| {
            for (cell_ref, replacement) in [
                (r#"<c r="K5""#, r#"<v>12.345</v></c>"#),
                (r#"<c r="L5""#, r#"<v>13</v></c>"#),
                (r#"<c r="M5""#, r#"<v>10</v></c>"#),
                (r#"<c r="N5""#, r#"<v>0</v></c>"#),
                (r#"<c r="O5""#, r#" t="inlineStr"><is><t>含税含运</t></is></c>"#),
            ] {
                let start = xml.find(cell_ref).unwrap();
                let rel_end = xml[start..].find("/>").unwrap();
                if cell_ref == r#"<c r="O5""# {
                    let s_pos = xml[start..start + rel_end].find(" s=").unwrap();
                    let style_attr = &xml[start + s_pos..start + rel_end];
                    let rebuilt = format!(r#"<c r="O5"{style_attr}{replacement}"#);
                    xml.replace_range(start..start + rel_end + 2, &rebuilt);
                } else {
                    let open = xml[start..start + rel_end].to_string();
                    xml.replace_range(start..start + rel_end + 2, &format!("{open}>{replacement}"));
                }
            }
            xml
        });

        let result = parse_files(
            &[json!({"file_name":"报价.xlsx","content_base64":STANDARD.encode(&filled)})],
            &source,
            &json!([]),
        )
        .unwrap();
        assert_eq!(result["issues"], json!([]));
        assert_eq!(result["rows"].as_array().unwrap().len(), 1);
        let quote = &result["rows"][0]["quote"];
        assert_eq!(quote["terms"]["unit_cost_gross"], "12.345");
        assert_eq!(quote["terms"]["input_tax_rate"], "0.13");
        assert_eq!(quote["terms"]["available_quantity"], "10");
        assert_eq!(quote["terms"]["freight_gross"], "0");
        assert_eq!(quote["internal_note"], "含税含运");
    }

    #[test]
    fn empty_delivery_regions_show_notice_and_pass_parser() {
        let rows = [json!({
            "line": {
                "line_id": "L1",
                "sku_id": "SKU1",
                "sku_code": "001",
                "product_name": "虚拟服务",
                "quantity": "1",
                "quantity_scale": 0,
                "delivery_terms": "线上开通",
                "allocations": []
            },
            "product": {"base_unit_name": "套"},
            "codes": "SUP-1"
        })];
        let bytes =
            quote_book(&json!({"inquiry_no": "IQ-EMPTY"}), "S1", "供货商", &rows, &HashMap::new()).unwrap();
        let sheets = quote_sheets(&bytes).unwrap();
        assert_eq!(sheets["报价表"][4].cells[9].value, "按交付要求");
        assert_eq!(
            sheets["配送需求"][3].cells[0].value,
            "本次询价未拆分具体配送地区，请按「报价表」中的交付要求执行。"
        );
    }
}
