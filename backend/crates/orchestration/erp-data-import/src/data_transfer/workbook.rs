use std::collections::HashMap;
use std::io::Cursor;
use std::result::Result as StdResult;
use std::time::Duration;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_sales::entity::sales_inquiry_pool::{
    DELIVERY_SHEET, INSTRUCTIONS_SHEET, POOL_DELIVERY_HEADERS, POOL_HEADERS as HEADERS, POOL_SHEET,
    POOL_TABLE_NAME, PoolTemplateVersion, automatic_delivery_formula,
};
use erp_support::FileAssetExt;
use image::{DynamicImage, GrayImage, ImageFormat, RgbImage};
use persistence_core::ReadExecutor;
use rust_xlsxwriter::{
    ConditionalFormatText, ConditionalFormatTextRule, DocProperties, Format, FormatAlign, FormatBorder,
    Formula, Image, ObjectMovement, Table, TableColumn, TableStyle, Workbook, Worksheet, XlsxError,
};
use serde_json::{Value, json};
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use zune_jpeg::JpegDecoder;

use super::business::BusinessTransfers;
use super::excel_style::{
    BADGE_DANGER_BG, BADGE_DANGER_FG, BADGE_SUCCESS_BG, BADGE_SUCCESS_FG, BADGE_WARNING_BG, BADGE_WARNING_FG,
    BANNER_BORDER, BANNER_META_BG, BORDER_LIGHT, BORDER_OUTER, GROUP_ALT_BG, HEADER_AMBER_BG,
    HEADER_AMBER_BORDER, HEADER_SLATE_BG, HEADER_SLATE_BORDER, INPUT_BG_EVEN, INPUT_BG_ODD, INPUT_BORDER,
    NAVY_DARK, SECTION_SLATE_BG, SECTION_SLATE_FG, TAB_NEUTRAL, TAB_PRIMARY, TAB_SECONDARY, TEXT_BODY,
    TEXT_LINK_HINT, TEXT_MUTED, TEXT_PRIMARY, ZEBRA_ALT_BG, base_format, configure_print_layout,
    configure_print_layout_plain, display_width_px, header_amber_format, header_slate_format,
    ignore_number_as_text_cols, row_height_px,
};
use super::{TransferKind, TransferResult};
use crate::{Error, Result};

const POOL_WIDTH_BOUNDS: [(u32, u32); 20] = [
    (IMAGE_CELL_WIDTH, IMAGE_CELL_WIDTH),
    (200, 290),
    (110, 210),
    (140, 210),
    (130, 200),
    (132, 168),
    (124, 165),
    (124, 165),
    (102, 132),
    (124, 200),
    (96, 124),
    (92, 118),
    (84, 108),
    (132, 185),
    (112, 112),
    (118, 118),
    (220, 220),
    (184, 210),
    (100, 100),
    (100, 100),
];
const POOL_TEXT_IGNORE_COLS: &[u16] = &[3, 4, 5, 6, 7, 8, 9, 13, 14, 15];
const DELIVERY_TEXT_IGNORE_COLS: &[u16] = &[1, 2, 4];
pub(super) const IMAGE_CELL_WIDTH: u32 = 128;
pub(super) const PRODUCT_ROW_HEIGHT: u32 = 112;
const IMAGE_SIZE: u32 = 88;
pub(super) const XLSX_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
impl BusinessTransfers {
    pub(super) async fn workbook(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
    ) -> Result<TransferResult> {
        if kind == TransferKind::SupplierQuoteArchive {
            return self.quote_archive(input, actor).await;
        }

        let rows = self.pool_source(input, actor).await?;
        let authorization = self.workbook_evidence("rows", &json!(rows), &rows).await?;
        let images = self.images(&rows).await?;
        let row_count = rows.len();

        let bytes = spawn_blocking(move || pool_workbook(&rows, &images))
            .await
            .map_err(|_| crate::errors::messages::data_transfer::generate_failed())??;
        if bytes.len() > 5 * 1024 * 1024 {
            return Err(crate::errors::messages::data_transfer::export_file_exceeded());
        }

        let mut result = TransferResult::file("公司商品池.xlsx".into(), XLSX_MIME, bytes, authorization)?;
        result.metadata = json!({"row_count":row_count});
        Ok(result)
    }
    pub(super) async fn images(&self, rows: &[Value]) -> Result<HashMap<String, Vec<u8>>> {
        let mut images = HashMap::new();
        for id in rows.iter().filter_map(|row| row["main_image_asset_id"].as_str()) {
            if images.contains_key(id) {
                continue;
            }
            let asset = self
                .db
                .file_assets()
                .find_by_id(id, &mut ReadExecutor::default())
                .await?
                .ok_or_else(crate::errors::messages::data_transfer::product_image_not_found)?;
            if asset.destroyed_at.is_some()
                || asset.expires_at.is_some_and(|at| at <= Instant::now())
                || asset.byte_size > 20 * 1024 * 1024
            {
                return Err(crate::errors::messages::data_transfer::product_image_unavailable());
            }

            let bytes = timeout(Duration::from_secs(60), self.storage.read(&asset.storage_object_key))
                .await
                .map_err(|_| crate::errors::messages::data_transfer::product_image_read_failed())?
                .map_err(|_| crate::errors::messages::data_transfer::product_image_failed())?;

            let jpeg = spawn_blocking(move || thumbnail(bytes))
                .await
                .map_err(|_| crate::errors::messages::data_transfer::product_image_conversion_failed())??;
            images.insert(id.into(), jpeg);
        }
        Ok(images)
    }
}
fn thumbnail(bytes: Vec<u8>) -> Result<Vec<u8>> {
    if bytes.len() > 20 * 1024 * 1024 {
        return Err(image_error());
    }
    let image = if image::guess_format(&bytes).map_err(|_| image_error())? == ImageFormat::Jpeg {
        jpeg_image(&bytes)?
    } else {
        let dimensions = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|_| image_error())?
            .into_dimensions()
            .map_err(|_| image_error())?;
        check_dimensions(dimensions.0, dimensions.1)?;
        image::load_from_memory(&bytes).map_err(|_| image_error())?
    };

    let thumbnail = image.thumbnail(152, 152);
    let mut out = Cursor::new(Vec::new());
    thumbnail.write_to(&mut out, ImageFormat::Png).map_err(|_| image_error())?;
    Ok(out.into_inner())
}
fn check_dimensions(width: u32, height: u32) -> Result<()> {
    if u64::from(width) * u64::from(height) > 40_000_000 {
        return Err(image_error());
    }
    Ok(())
}
fn jpeg_image(bytes: &[u8]) -> Result<DynamicImage> {
    // 复用关闭 SIMD 特性的解码器，避免本地 Cranelift 编译器不支持的 NEON 指令。
    let mut decoder = JpegDecoder::new(Cursor::new(bytes));
    decoder.decode_headers().map_err(|_| image_error())?;
    let info = decoder.info().ok_or_else(image_error)?;
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    check_dimensions(width, height)?;

    let decoded = decoder.decode().map_err(|_| image_error())?;
    if decoded.len() == (u64::from(width) * u64::from(height)) as usize {
        return GrayImage::from_raw(width, height, decoded)
            .map(DynamicImage::ImageLuma8)
            .ok_or_else(image_error);
    }
    RgbImage::from_raw(width, height, decoded).map(DynamicImage::ImageRgb8).ok_or_else(image_error)
}

fn image_error() -> Error {
    crate::errors::messages::data_transfer::image_invalid()
}
pub(super) fn xlsx(error: XlsxError) -> Error {
    let _ = error;
    crate::errors::messages::data_transfer::file_generate_failed()
}
pub(super) fn text(row: &Value, field: &str) -> String {
    row[field].as_str().map(str::to_owned).unwrap_or_default()
}
fn pool_workbook(rows: &[Value], images: &HashMap<String, Vec<u8>>) -> Result<Vec<u8>> {
    pool_book(rows, images)?.save_to_buffer().map_err(xlsx)
}

fn pool_book(rows: &[Value], images: &HashMap<String, Vec<u8>>) -> Result<Workbook> {
    let mut book = Workbook::new();
    book.set_properties(
        &DocProperties::new()
            .set_title("公司商品池")
            .set_subject(PoolTemplateVersion::CURRENT.marker())
            .set_author("公司商品池"),
    );

    let widths = measure_pool_widths(rows);
    let sheet = book.add_worksheet();
    sheet.set_name(POOL_SHEET).map_err(xlsx)?;
    configure_pool_sheet(sheet, &widths).map_err(xlsx)?;
    sheet
        .merge_range(
            0,
            0,
            0,
            17,
            "填写提示：请在右侧黄色区域填写「需求数量」以选中商品，并在「配送需求」页填写收货地址及数量；发送客户前请自行处理内部展示列。",
            &pool_notice_format(),
        )
        .map_err(xlsx)?;
    pool_rows(sheet, rows, images)?;

    let cols: Vec<_> = HEADERS
        .iter()
        .enumerate()
        .map(|(col, name)| TableColumn::new().set_header(*name).set_header_format(pool_header_format(col)))
        .collect();
    sheet
        .add_table(
            1,
            0,
            u32::try_from(rows.len() + 1)
                .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?,
            19,
            &Table::new()
                .set_name(POOL_TABLE_NAME)
                .set_style(TableStyle::None)
                .set_banded_rows(false)
                .set_columns(&cols),
        )
        .map_err(xlsx)?;
    if !rows.is_empty() {
        let last_row = u32::try_from(rows.len() + 1)
            .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
        ignore_number_as_text_cols(sheet, 2, last_row, POOL_TEXT_IGNORE_COLS).map_err(xlsx)?;
    }

    delivery_sheet(&mut book, rows).map_err(xlsx)?;
    pool_notes(&mut book)?;
    Ok(book)
}

fn measure_pool_widths(rows: &[Value]) -> [u32; HEADERS.len()] {
    let mut raw_max = [0u32; HEADERS.len()];
    for (i, row) in rows.iter().enumerate() {
        let values = pool_values(row, i);
        for (col, value) in values.iter().enumerate() {
            if col == 0 || (14..=16).contains(&col) || col >= 18 {
                continue;
            }
            let width = display_width_px(value);
            if width > raw_max[col] {
                raw_max[col] = width;
            }
        }
    }
    let mut widths = [0u32; HEADERS.len()];
    for (col, (min_px, max_px)) in POOL_WIDTH_BOUNDS.iter().enumerate() {
        widths[col] = if col == 0 {
            IMAGE_CELL_WIDTH
        } else {
            display_width_px(HEADERS[col]).max(raw_max[col]).clamp(*min_px, *max_px)
        };
    }
    widths
}

fn pool_notice_format() -> Format {
    base_format()
        .set_font_size(9.5)
        .set_font_color(TEXT_MUTED)
        .set_background_color(BANNER_META_BG)
        .set_align(FormatAlign::Left)
        .set_indent(1)
        .set_border_top(FormatBorder::Medium)
        .set_border_top_color(NAVY_DARK)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_bottom_color(BANNER_BORDER)
        .set_border_left(FormatBorder::Thin)
        .set_border_left_color(BORDER_OUTER)
        .set_border_right(FormatBorder::Thin)
        .set_border_right_color(BORDER_OUTER)
        .set_num_format("@")
}

fn pool_header_format(col: usize) -> Format {
    if (14..=16).contains(&col) {
        return header_amber_format().set_num_format("@");
    }
    let left_color = if col == 0 {
        BORDER_OUTER
    } else if col == 17 {
        HEADER_AMBER_BORDER
    } else {
        HEADER_SLATE_BORDER
    };
    let right_color = if col == 13 {
        HEADER_AMBER_BORDER
    } else if col == 17 {
        BORDER_OUTER
    } else {
        HEADER_SLATE_BORDER
    };
    base_format()
        .set_font_size(10.5)
        .set_bold()
        .set_font_color("FFFFFF")
        .set_background_color(HEADER_SLATE_BG)
        .set_align(FormatAlign::Center)
        .set_border_top(FormatBorder::Thin)
        .set_border_top_color(HEADER_SLATE_BORDER)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_bottom_color(HEADER_SLATE_BORDER)
        .set_border_left(FormatBorder::Thin)
        .set_border_left_color(left_color)
        .set_border_right(FormatBorder::Thin)
        .set_border_right_color(right_color)
        .set_num_format("@")
}

fn pool_cell_format(col: usize, is_alt: bool, is_last_row: bool, is_voucher: bool) -> Format {
    if col >= 18 {
        return base_format().set_font_size(10).set_num_format("@");
    }
    if (14..=16).contains(&col) {
        let bg = if is_alt { INPUT_BG_ODD } else { INPUT_BG_EVEN };
        let mut format = base_format()
            .set_font_size(10.5)
            .set_font_color(TEXT_PRIMARY)
            .set_background_color(bg)
            .set_align(if col == 16 { FormatAlign::Left } else { FormatAlign::Right })
            .set_indent(1)
            .set_border_top(FormatBorder::Thin)
            .set_border_top_color(INPUT_BORDER)
            .set_border_left(FormatBorder::Thin)
            .set_border_left_color(if col == 14 { HEADER_AMBER_BORDER } else { INPUT_BORDER })
            .set_border_right(FormatBorder::Thin)
            .set_border_right_color(if col == 16 { HEADER_AMBER_BORDER } else { INPUT_BORDER })
            .set_num_format("@");
        if is_last_row {
            format = format.set_border_bottom(FormatBorder::Medium).set_border_bottom_color(HEADER_AMBER_BG);
        } else {
            format = format.set_border_bottom(FormatBorder::Thin).set_border_bottom_color(INPUT_BORDER);
        }
        return format;
    }

    let bg = if is_alt { ZEBRA_ALT_BG } else { "FFFFFF" };
    let mut format = base_format()
        .set_background_color(bg)
        .set_border_top(FormatBorder::Hair)
        .set_border_top_color(BORDER_LIGHT)
        .set_border_left(if col == 0 || col == 17 { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_left_color(if col == 0 {
            BORDER_OUTER
        } else if col == 17 {
            HEADER_AMBER_BORDER
        } else {
            BORDER_LIGHT
        })
        .set_border_right(if col == 13 || col == 17 { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_right_color(if col == 13 {
            HEADER_AMBER_BORDER
        } else if col == 17 {
            BORDER_OUTER
        } else {
            BORDER_LIGHT
        })
        .set_num_format("@");
    if is_last_row {
        format = format.set_border_bottom(FormatBorder::Medium).set_border_bottom_color(HEADER_SLATE_BG);
    } else {
        format = format.set_border_bottom(FormatBorder::Thin).set_border_bottom_color(BORDER_LIGHT);
    }

    match col {
        0 => format.set_font_size(10).set_font_color(TEXT_MUTED).set_align(FormatAlign::Center),
        1 => format
            .set_font_size(10.5)
            .set_bold()
            .set_font_color(TEXT_PRIMARY)
            .set_align(FormatAlign::Left)
            .set_indent(1),
        5 | 6 => format
            .set_font_size(10)
            .set_bold()
            .set_font_color(TEXT_PRIMARY)
            .set_align(FormatAlign::Right)
            .set_indent(1),
        7 | 8 => {
            format.set_font_size(10).set_font_color(TEXT_BODY).set_align(FormatAlign::Right).set_indent(1)
        },
        10..=12 => format.set_font_size(10).set_font_color(TEXT_BODY).set_align(FormatAlign::Center),
        3 | 4 | 9 | 13 => {
            format.set_font_size(10).set_font_color(TEXT_MUTED).set_align(FormatAlign::Left).set_indent(1)
        },
        17 => format
            .set_font_size(9.5)
            .set_font_color(if is_voucher { TEXT_MUTED } else { TEXT_LINK_HINT })
            .set_align(FormatAlign::Left)
            .set_indent(1),
        _ => format.set_font_size(10).set_font_color(TEXT_BODY).set_align(FormatAlign::Left).set_indent(1),
    }
}

fn configure_pool_sheet(sheet: &mut Worksheet, widths: &[u32; HEADERS.len()]) -> StdResult<(), XlsxError> {
    sheet.set_screen_gridlines(false).set_tab_color(TAB_PRIMARY);
    sheet.set_freeze_panes(2, 2)?;
    configure_print_layout(sheet, 1, 1)?;
    sheet.set_row_height(0, 30.0)?;
    sheet.set_row_height(1, 30.0)?;
    for (col, &width) in widths.iter().enumerate() {
        let col = u16::try_from(col).map_err(|_| {
            XlsxError::ParameterError(
                crate::errors::messages::data_transfer::WRITE_ROW_PARAMETER_ERROR.into(),
            )
        })?;
        sheet.set_column_width_pixels(col, width)?;
    }
    sheet.set_column_hidden(18)?.set_column_hidden(19)?;
    Ok(())
}

fn delivery_sheet(book: &mut Workbook, rows: &[Value]) -> StdResult<(), XlsxError> {
    let sheet = book.add_worksheet();
    sheet.set_name(DELIVERY_SHEET)?.set_screen_gridlines(false).set_tab_color(TAB_SECONDARY);
    sheet.set_freeze_panes(1, 3)?;
    configure_print_layout(sheet, 0, 0)?;
    configure_delivery_sheet(sheet)?;
    sheet.set_column_hidden(16)?.set_column_hidden(17)?;
    delivery_colors(sheet)?;

    let last_active_index = rows.iter().rposition(|row| row["product_kind"] != "VOUCHER");
    let mut active_pos = 0usize;
    let mut last_active_row = 0u32;

    for (i, row) in rows.iter().enumerate() {
        if row["product_kind"] == "VOUCHER" {
            continue;
        }
        let n = u32::try_from(i + 1).map_err(|_| {
            XlsxError::ParameterError(
                crate::errors::messages::data_transfer::DELIVERY_SHEET_PARAMETER_ERROR.into(),
            )
        })?;
        let is_alt = active_pos % 2 == 1;
        let is_last = last_active_index == Some(i);
        active_pos += 1;
        last_active_row = n;

        sheet.set_row_height(n, 32.0)?;
        for col in [3u16, 4, 5, 6, 7, 8, 10, 11] {
            sheet.write_blank(n, col, &delivery_cell_format(usize::from(col), is_alt, is_last))?;
        }
        quantity_checks(sheet, n, is_alt, is_last)?;
        for (col, field) in [(0u16, "商品名称"), (1, "SKU 编号"), (2, "SPU 编号"), (9, "需求数量")]
        {
            let formula = automatic_delivery_formula(&format!("line-{}", i + 1), field);
            sheet.write_formula_with_format(
                n,
                col,
                Formula::new(formula).set_result(""),
                &delivery_cell_format(usize::from(col), is_alt, is_last),
            )?;
        }
    }
    if last_active_row >= 1 {
        ignore_number_as_text_cols(sheet, 1, last_active_row, DELIVERY_TEXT_IGNORE_COLS)?;
    }
    Ok(())
}

fn delivery_column_default_format(col: usize) -> Format {
    let mut format = base_format().set_font_size(10).set_font_color(TEXT_BODY);
    format = match col {
        0 => format.set_bold().set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Left).set_indent(1),
        1 | 2 => format.set_font_color(TEXT_MUTED).set_align(FormatAlign::Left).set_indent(1),
        9 | 12..=14 => format.set_align(FormatAlign::Right).set_indent(1),
        10 | 15 => format.set_align(FormatAlign::Center),
        _ => format.set_align(FormatAlign::Left).set_indent(1),
    };
    if (12..=14).contains(&col) { format.set_num_format("General") } else { format.set_num_format("@") }
}

fn delivery_cell_format(col: usize, is_alt: bool, is_last_row: bool) -> Format {
    if col >= 16 {
        return base_format().set_font_size(10);
    }
    let is_editable = (3..=11).contains(&col);
    if is_editable {
        let bg = if is_alt { INPUT_BG_ODD } else { INPUT_BG_EVEN };
        let mut format = base_format()
            .set_font_size(10)
            .set_font_color(TEXT_PRIMARY)
            .set_background_color(bg)
            .set_border_top(FormatBorder::Thin)
            .set_border_top_color(INPUT_BORDER)
            .set_border_left(FormatBorder::Thin)
            .set_border_left_color(if col == 3 { HEADER_AMBER_BORDER } else { INPUT_BORDER })
            .set_border_right(FormatBorder::Thin)
            .set_border_right_color(if col == 11 { HEADER_AMBER_BORDER } else { INPUT_BORDER })
            .set_num_format("@");
        if is_last_row {
            format = format.set_border_bottom(FormatBorder::Medium).set_border_bottom_color(HEADER_AMBER_BG);
        } else {
            format = format.set_border_bottom(FormatBorder::Thin).set_border_bottom_color(INPUT_BORDER);
        }
        return match col {
            9 => format.set_bold().set_align(FormatAlign::Right).set_indent(1),
            10 => format.set_align(FormatAlign::Center),
            _ => format.set_align(FormatAlign::Left).set_indent(1),
        };
    }

    let bg = if col >= 12 {
        if is_alt { GROUP_ALT_BG } else { ZEBRA_ALT_BG }
    } else if is_alt {
        ZEBRA_ALT_BG
    } else {
        "FFFFFF"
    };
    let mut format = base_format()
        .set_font_size(10)
        .set_background_color(bg)
        .set_border_top(FormatBorder::Hair)
        .set_border_top_color(BORDER_LIGHT)
        .set_border_bottom(if is_last_row { FormatBorder::Medium } else { FormatBorder::Hair })
        .set_border_bottom_color(if is_last_row { HEADER_SLATE_BG } else { BORDER_LIGHT })
        .set_border_left(if col == 0 || col == 12 { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_left_color(if col == 0 {
            BORDER_OUTER
        } else if col == 12 {
            HEADER_AMBER_BORDER
        } else {
            BORDER_LIGHT
        })
        .set_border_right(if col == 2 || col == 15 { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_right_color(if col == 2 {
            HEADER_AMBER_BORDER
        } else if col == 15 {
            BORDER_OUTER
        } else {
            BORDER_LIGHT
        });

    format = match col {
        0 => format.set_bold().set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Left).set_indent(1),
        1 | 2 => format.set_font_color(TEXT_MUTED).set_align(FormatAlign::Left).set_indent(1),
        12..=14 => format.set_font_color(TEXT_BODY).set_align(FormatAlign::Right).set_indent(1),
        15 => format.set_bold().set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Center),
        _ => format.set_font_color(TEXT_BODY).set_align(FormatAlign::Left).set_indent(1),
    };
    if (12..=14).contains(&col) { format.set_num_format("General") } else { format.set_num_format("@") }
}

fn configure_delivery_sheet(sheet: &mut Worksheet) -> StdResult<(), XlsxError> {
    let headers = POOL_DELIVERY_HEADERS
        .iter()
        .chain(PoolTemplateVersion::CURRENT.check_headers())
        .copied()
        .collect::<Vec<_>>();
    let widths_px: [u32; 18] =
        [230, 165, 155, 116, 150, 108, 108, 108, 280, 116, 136, 195, 116, 116, 116, 132, 110, 140];
    sheet.set_row_height(0, 30.0)?;
    for (col_idx, &width) in widths_px.iter().enumerate() {
        let col = u16::try_from(col_idx).map_err(|_| {
            XlsxError::ParameterError(
                crate::errors::messages::data_transfer::WRITE_ROW_PARAMETER_ERROR.into(),
            )
        })?;
        sheet.set_column_width_pixels(col, width)?;
        if col_idx < 16 {
            sheet.set_column_format(col, &delivery_column_default_format(col_idx))?;
        }
        let header_fmt = header_slate_format(col_idx == 0, col_idx == 15);
        sheet.write_string_with_format(0, col, headers[col_idx], &header_fmt)?;
    }
    Ok(())
}

fn delivery_colors(sheet: &mut Worksheet) -> StdResult<(), XlsxError> {
    for (label, bg, fg) in [
        ("数量一致", BADGE_SUCCESS_BG, BADGE_SUCCESS_FG),
        ("尚未分配完", BADGE_WARNING_BG, BADGE_WARNING_FG),
        ("超出需求数量", BADGE_DANGER_BG, BADGE_DANGER_FG),
        ("数量格式错误", BADGE_DANGER_BG, BADGE_DANGER_FG),
    ] {
        let rule = ConditionalFormatText::new()
            .set_rule(ConditionalFormatTextRule::Contains(label.into()))
            .set_format(Format::new().set_bold().set_background_color(bg).set_font_color(fg));
        sheet.add_conditional_format(1, 15, 9999, 15, &rule)?;
    }
    Ok(())
}

fn quantity_checks(sheet: &mut Worksheet, row: u32, is_alt: bool, is_last: bool) -> StdResult<(), XlsxError> {
    let n = row + 1;
    let criterion =
        format!("SUBSTITUTE(SUBSTITUTE(SUBSTITUTE(R{n},\"~\",\"~~\"),\"*\",\"~*\"),\"?\",\"~?\")");
    let formulas = [
        format!(
            "IF(B{n}=\"\",\"\",INDEX(InquirySelection[需求数量],MATCH(B{n},InquirySelection[SKU 编号],0)))"
        ),
        format!("IF(B{n}=\"\",\"\",SUMIF($R$2:$R$10000,{criterion},$Q$2:$Q$10000))"),
        format!("IF(B{n}=\"\",\"\",IFERROR(ROUND(M{n}-N{n},6),\"数量格式错误\"))"),
        format!(
            "IF(B{n}=\"\",\"\",IF(COUNTIFS($R$2:$R$10000,{criterion},$Q$2:$Q$10000,\"数量格式错误\")>0,\"数量格式错误\",IF(O{n}=0,\"数量一致\",IF(O{n}>0,\"尚未分配完\",\"超出需求数量\"))))"
        ),
        format!(
            "IF(J{n}=\"\",0,IFERROR(IF(AND(VALUE(J{n})>0,ROUND(VALUE(J{n}),6)=VALUE(J{n})),VALUE(J{n}),\"数量格式错误\"),\"数量格式错误\"))"
        ),
        format!("IF(B{n}=\"\",\"\",\"sku:\"&B{n})"),
    ];
    for (i, formula) in formulas.iter().enumerate() {
        let col_idx = i + 12;
        let col = u16::try_from(col_idx).map_err(|_| {
            XlsxError::ParameterError(
                crate::errors::messages::data_transfer::WRITE_ROW_PARAMETER_ERROR.into(),
            )
        })?;
        if col_idx < 16 {
            sheet.write_formula_with_format(
                row,
                col,
                Formula::new(formula).set_result(""),
                &delivery_cell_format(col_idx, is_alt, is_last),
            )?;
        } else {
            sheet.write_formula(row, col, Formula::new(formula).set_result(""))?;
        }
    }
    Ok(())
}

fn pool_rows(sheet: &mut Worksheet, rows: &[Value], images: &HashMap<String, Vec<u8>>) -> Result<()> {
    let last_idx = rows.len().saturating_sub(1);
    for (i, row) in rows.iter().enumerate() {
        let n = u32::try_from(i + 2)
            .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
        let is_alt = i % 2 == 1;
        let is_last = i == last_idx;
        let is_voucher = row["product_kind"] == "VOUCHER";
        let image = row["main_image_asset_id"].as_str().and_then(|id| images.get(id));
        let mut values = pool_values(row, i);
        if image.is_some() {
            values[0].clear();
        }

        for (col, value) in values.iter().enumerate() {
            let column = u16::try_from(col)
                .map_err(|_| crate::errors::messages::data_transfer::pool_rows_invalid())?;
            let fmt = pool_cell_format(col, is_alt, is_last, is_voucher);
            sheet.write_string_with_format(n, column, value, &fmt).map_err(xlsx)?;
        }
        sheet.set_row_height_pixels(n, PRODUCT_ROW_HEIGHT).map_err(xlsx)?;
        if let Some(bytes) = image {
            insert_product_image(sheet, n, bytes)?;
        }
    }
    Ok(())
}

pub(super) fn insert_product_image(sheet: &mut Worksheet, row: u32, bytes: &[u8]) -> Result<()> {
    insert_product_image_in_row(sheet, row, PRODUCT_ROW_HEIGHT, bytes)
}

pub(super) fn insert_product_image_in_row(
    sheet: &mut Worksheet,
    row: u32,
    row_height: u32,
    bytes: &[u8],
) -> Result<()> {
    let (width, height) = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| image_error())?
        .into_dimensions()
        .map_err(|_| image_error())?;
    let longest = width.max(height);
    if longest == 0 {
        return Err(image_error());
    }

    // 图片已由 thumbnail 限制为 152px；按等比缩放后的尺寸计算留白。
    let x = IMAGE_CELL_WIDTH.saturating_sub(width * IMAGE_SIZE / longest) / 2;
    let y = row_height.saturating_sub(height * IMAGE_SIZE / longest) / 2;
    let image = Image::new_from_buffer(bytes).map_err(xlsx)?;
    sheet
        .insert_image_with_offset(
            row,
            0,
            &image
                .set_scale_to_size(IMAGE_SIZE, IMAGE_SIZE, true)
                .set_object_movement(ObjectMovement::MoveAndSizeWithCells),
            x,
            y,
        )
        .map_err(xlsx)?;
    Ok(())
}

fn pool_notes(book: &mut Workbook) -> Result<()> {
    let notes = book.add_worksheet();
    notes.set_name(INSTRUCTIONS_SHEET).map_err(xlsx)?.set_screen_gridlines(false).set_tab_color(TAB_NEUTRAL);
    configure_print_layout_plain(notes).map_err(xlsx)?;

    let col_widths = [164u32, 660];
    notes.set_column_width_pixels(0, col_widths[0]).map_err(xlsx)?;
    notes.set_column_width_pixels(1, col_widths[1]).map_err(xlsx)?;

    let items = [
        ("模板版本", PoolTemplateVersion::CURRENT.marker()),
        (
            "填写要求",
            "每个地址填写一行。多地址时复制该商品整行，分别填写收件信息和配送数量；填写后导回系统校验。",
        ),
        (
            "选品规则",
            "在「选品」页右侧黄色区域填写「需求数量」即表示选中商品；未填写需求数量的商品不会导入询价，卡券不参与销售询价。",
        ),
        (
            "数量核对",
            "「配送需求」页右侧核对列会自动计算已分配数量与剩余数量，全部显示「数量一致」后即可导回系统。",
        ),
        (
            "注意事项",
            "请勿修改表头名称、隐藏列及模板版本标识，勿在单元格中使用自定义公式；发送客户前可按需隐藏或删除内部展示列。",
        ),
    ];
    let last_idx = items.len() - 1;
    for (idx, (label, content)) in items.iter().enumerate() {
        let row =
            u32::try_from(idx).map_err(|_| crate::errors::messages::data_transfer::file_generate_failed())?;
        let is_first = idx == 0;
        let is_last = idx == last_idx;

        let label_fmt = if is_first {
            base_format()
                .set_font_size(10.5)
                .set_bold()
                .set_font_color("FFFFFF")
                .set_background_color(HEADER_SLATE_BG)
                .set_align(FormatAlign::Left)
                .set_indent(1)
                .set_border_top(FormatBorder::Medium)
                .set_border_top_color(NAVY_DARK)
                .set_border_bottom(FormatBorder::Thin)
                .set_border_bottom_color(BANNER_BORDER)
                .set_border_left(FormatBorder::Thin)
                .set_border_left_color(BORDER_OUTER)
                .set_border_right(FormatBorder::Thin)
                .set_border_right_color(HEADER_SLATE_BORDER)
                .set_num_format("@")
        } else {
            base_format()
                .set_font_size(10)
                .set_bold()
                .set_font_color(SECTION_SLATE_FG)
                .set_background_color(BANNER_META_BG)
                .set_align(FormatAlign::Left)
                .set_indent(1)
                .set_border_top(FormatBorder::Thin)
                .set_border_top_color(BORDER_LIGHT)
                .set_border_bottom(if is_last { FormatBorder::Medium } else { FormatBorder::Thin })
                .set_border_bottom_color(if is_last { HEADER_SLATE_BG } else { BORDER_LIGHT })
                .set_border_left(FormatBorder::Thin)
                .set_border_left_color(BORDER_OUTER)
                .set_border_right(FormatBorder::Thin)
                .set_border_right_color(BORDER_LIGHT)
                .set_num_format("@")
        };

        let content_fmt = if is_first {
            base_format()
                .set_font_size(10.5)
                .set_bold()
                .set_font_color(SECTION_SLATE_FG)
                .set_background_color(SECTION_SLATE_BG)
                .set_align(FormatAlign::Left)
                .set_indent(1)
                .set_border_top(FormatBorder::Medium)
                .set_border_top_color(NAVY_DARK)
                .set_border_bottom(FormatBorder::Thin)
                .set_border_bottom_color(BANNER_BORDER)
                .set_border_left(FormatBorder::Thin)
                .set_border_left_color(BANNER_BORDER)
                .set_border_right(FormatBorder::Thin)
                .set_border_right_color(BORDER_OUTER)
                .set_num_format("@")
        } else {
            base_format()
                .set_font_size(10)
                .set_font_color(TEXT_BODY)
                .set_background_color("FFFFFF")
                .set_align(FormatAlign::Left)
                .set_indent(1)
                .set_border_top(FormatBorder::Thin)
                .set_border_top_color(BORDER_LIGHT)
                .set_border_bottom(if is_last { FormatBorder::Medium } else { FormatBorder::Thin })
                .set_border_bottom_color(if is_last { HEADER_SLATE_BG } else { BORDER_LIGHT })
                .set_border_left(FormatBorder::Thin)
                .set_border_left_color(BORDER_LIGHT)
                .set_border_right(FormatBorder::Thin)
                .set_border_right_color(BORDER_OUTER)
                .set_num_format("@")
        };

        notes.write_string_with_format(row, 0, *label, &label_fmt).map_err(xlsx)?;
        notes.write_string_with_format(row, 1, *content, &content_fmt).map_err(xlsx)?;
        let height =
            if is_first { 34 } else { row_height_px(&[*label, *content], &col_widths, 36, 22, 16, 120) };
        notes.set_row_height_pixels(row, height).map_err(xlsx)?;
    }
    Ok(())
}

fn pool_values(row: &Value, i: usize) -> Vec<String> {
    let codes = row["supplier_codes"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("、"))
        .unwrap_or_default();
    let mut values = vec![
        "暂无图片".into(),
        text(row, "name"),
        text(row, "specification"),
        text(row, "sku_no"),
        text(row, "product_no"),
        text(row, "sales_visible_price_gross"),
        text(row, "bulk_price_gross"),
        text(row, "market_price"),
        text(row, "bulk_min_quantity"),
        codes,
        format!("{} 家可供", row["supplier_count"]),
        match row["product_kind"].as_str() {
            Some("PHYSICAL") => "实物商品",
            Some("VOUCHER") => "卡券",
            Some("VIRTUAL") => "虚拟商品",
            Some("OFFLINE_SERVICE") => "线下服务",
            _ => "未知类型",
        }
        .into(),
        text(row, "base_unit_name"),
        text(row, "barcode"),
        String::new(),
        String::new(),
        String::new(),
        "填写需求数量后参与询价".into(),
        text(row, "base_unit_code"),
        format!("line-{}", i + 1),
    ];
    if row["product_kind"] == "VOUCHER" {
        values[17] = "卡券不适用销售询价".into();
    }
    values
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use zip::write::SimpleFileOptions;
    use zip::{ZipArchive, ZipWriter};

    use super::*;
    use crate::sales_inquiry_import::parse;
    #[test]
    fn generated_pool_v4_roundtrips_through_real_inquiry_parser() {
        let row = json!({"name":"礼盒","sku_no":"001-A*","product_no":"P1","specification":"红","sales_visible_price_gross":"123456.1234","base_unit_code":"BOX","base_unit_name":"盒","product_kind":"PHYSICAL","supplier_count":1,"supplier_codes":["S1"]});
        let bytes = pool_workbook(&[row], &HashMap::new()).unwrap();
        let parsed = parse::parse(&bytes).unwrap();
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(parsed.product_sheet, "选品");
        assert!(parsed.automatic_delivery);
    }

    fn filled_pool_bytes() -> Vec<u8> {
        let rows = [
            json!({"name":"=1+1 礼盒","sku_no":"001-A*","product_no":"000-SPU","specification":"红","sales_visible_price_gross":"999.9999","bulk_price_gross":"888.8888","base_unit_code":"BOX","base_unit_name":"盒","product_kind":"PHYSICAL","supplier_count":1,"supplier_codes":["private-supplier"]}),
            json!({"name":"未选商品","sku_no":"002","product_no":"P2","base_unit_code":"PCS","product_kind":"PHYSICAL","supplier_count":0}),
        ];
        let mut book = pool_book(&rows, &HashMap::new()).unwrap();
        let sheet = book.worksheet_from_name(POOL_SHEET).unwrap();
        for (column, value) in [(14, "2.500001"), (15, "12.5001"), (16, "客户填写备注")] {
            sheet.write_string(2, column, value).unwrap();
        }

        let sheet = book.worksheet_from_name(DELIVERY_SHEET).unwrap();
        for (column, value) in [
            (3, "张三"),
            (4, "0013800000000"),
            (5, "广东省"),
            (6, "深圳市"),
            (7, "南山区"),
            (8, "科技园 001 号"),
            (10, "2027-01-02"),
            (11, "工作日配送"),
        ] {
            sheet.write_string(1, column, value).unwrap();
        }
        book.save_to_buffer().unwrap()
    }

    fn replace_shared_text(bytes: Vec<u8>, from: &str, to: &str) -> Vec<u8> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).unwrap();
            let name = file.name().to_string();
            let mut content = Vec::new();
            file.read_to_end(&mut content).unwrap();
            if name == "xl/sharedStrings.xml" {
                let xml = String::from_utf8(content).unwrap();
                assert!(xml.contains(from));
                content = xml.replace(from, to).into_bytes();
            }
            writer.start_file(name, SimpleFileOptions::default()).unwrap();
            writer.write_all(&content).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn filled_export_preserves_exact_demand_and_never_imports_display_prices_or_supplier() {
        let parsed = parse::parse(&filled_pool_bytes()).unwrap();
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(parsed.products.len(), 1);
        let product = &parsed.products[0];
        assert_eq!(product.number, 3);
        assert_eq!(
            product.cells.iter().map(|cell| cell.value.as_str()).collect::<Vec<_>>(),
            ["001-A*", "=1+1 礼盒", "红", "BOX", "2.500001", "12.5001", "客户填写备注"]
        );
        assert!(product.cells.iter().all(|cell| cell.text && !cell.formula));

        assert_eq!(parsed.deliveries.len(), 1);
        assert_eq!(
            parsed.deliveries[0].cells.iter().map(|cell| cell.value.as_str()).collect::<Vec<_>>(),
            [
                "001-A*",
                "张三",
                "0013800000000",
                "广东省",
                "深圳市",
                "南山区",
                "科技园 001 号",
                "2.500001",
                "2027-01-02",
                "工作日配送"
            ]
        );
        assert!(parsed.deliveries[0].cells.iter().all(|cell| !cell.formula));
    }

    #[test]
    fn filled_export_accepts_legacy_price_header_and_rejects_both_price_names() {
        let bytes = filled_pool_bytes();
        let legacy = replace_shared_text(bytes.clone(), "<t>销售价</t>", "<t>销售参考价</t>");
        let parsed = parse::parse(&legacy).unwrap();
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(parsed.products[0].cells[5].value, "12.5001");

        let duplicate = replace_shared_text(bytes, "<t>条码</t>", "<t>销售参考价</t>");
        assert!(
            matches!(parse::parse(&duplicate), Err(Error::ValidationError(message)) if message.contains("重复表头"))
        );
    }

    #[test]
    fn valid_png_and_jpeg_are_bounded_thumbnails() {
        let image = DynamicImage::new_rgb8(32, 32);
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, ImageFormat::Png).unwrap();
        for bytes in [png.into_inner(), include_bytes!("fixtures/workbook.jpg").to_vec()] {
            let result = thumbnail(bytes).unwrap();
            let dimensions = image::ImageReader::new(Cursor::new(result))
                .with_guessed_format()
                .unwrap()
                .into_dimensions()
                .unwrap();
            assert!(dimensions.0 <= 152 && dimensions.1 <= 152);
        }
    }
    #[test]
    fn unsupported_image_bytes_are_rejected() {
        assert!(thumbnail(vec![1, 2, 3]).is_err());
    }

    #[test]
    fn pool_images_keep_aspect_ratio_and_centered_padding() {
        for (width, height, x, y, cx, cy) in
            [(152, 76, 20, 34, 88, 44), (76, 152, 42, 12, 44, 88), (152, 152, 20, 12, 88, 88)]
        {
            let mut image = Cursor::new(Vec::new());
            DynamicImage::new_rgb8(width, height).write_to(&mut image, ImageFormat::Png).unwrap();
            let row =
                json!({"name":"礼盒","sku_no":"001","product_kind":"PHYSICAL","main_image_asset_id":"image"});
            let bytes =
                pool_workbook(&[row], &HashMap::from([("image".into(), image.into_inner())])).unwrap();
            assert!(parse::parse(&bytes).unwrap().errors.is_empty());

            let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
            let mut drawing = String::new();
            archive.by_name("xl/drawings/drawing1.xml").unwrap().read_to_string(&mut drawing).unwrap();
            assert!(drawing.contains(&format!("<xdr:colOff>{}</xdr:colOff>", x * 9525)));
            assert!(drawing.contains(&format!("<xdr:rowOff>{}</xdr:rowOff>", y * 9525)));
            assert!(drawing.contains(&format!("<a:ext cx=\"{}\" cy=\"{}\"/>", cx * 9525, cy * 9525)));
        }
    }

    #[test]
    fn pool_rejects_invalid_image_without_producing_a_partial_workbook() {
        let row = json!({"main_image_asset_id":"broken"});
        assert!(pool_workbook(&[row], &HashMap::from([("broken".into(), vec![1, 2, 3])])).is_err());
    }

    #[test]
    fn pool_workbook_applies_executive_slate_and_amber_styling_across_all_sheets() {
        let rows = [
            json!({"name":"礼盒甲","sku_no":"00123","product_no":"000-SPU","specification":"标准装","sales_visible_price_gross":"128.00","bulk_price_gross":"98.50","market_price":"168.00","bulk_min_quantity":"10","barcode":"6922208443271","base_unit_code":"BOX","base_unit_name":"盒","product_kind":"PHYSICAL","supplier_count":2,"supplier_codes":["001","002"]}),
            json!({"name":"电子卡券","sku_no":"00456","product_no":"001-SPU","base_unit_code":"PCS","base_unit_name":"张","product_kind":"VOUCHER","supplier_count":1,"supplier_codes":["003"]}),
        ];
        let bytes = pool_workbook(&rows, &HashMap::new()).unwrap();
        assert!(parse::parse(&bytes).unwrap().errors.is_empty());

        let xml_entry = |path: &str| {
            let mut archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
            let mut text = String::new();
            archive.by_name(path).unwrap().read_to_string(&mut text).unwrap();
            text
        };

        let styles = xml_entry("xl/styles.xml");
        for expected in [
            "微软雅黑",
            "243B53",
            "B45309",
            "FFFBEB",
            "FEF6D8",
            "F8FAFC",
            "DCFCE7",
            "166534",
            "FEF3C7",
            "92400E",
            "FEE2E2",
            "991B1B",
        ] {
            assert!(styles.contains(expected), "missing style token: {expected}");
        }

        let workbook = xml_entry("xl/workbook.xml");
        assert!(workbook.contains("_xlnm.Print_Titles"));

        let pool = xml_entry("xl/worksheets/sheet1.xml");
        let delivery = xml_entry("xl/worksheets/sheet2.xml");
        let notes = xml_entry("xl/worksheets/sheet3.xml");

        assert!(pool.contains("1E3A5F"));
        assert!(pool.contains(r#"ySplit="2""#) && pool.contains(r#"xSplit="2""#));
        assert!(pool.contains(r#"numberStoredAsText="1""#));
        assert!(delivery.contains("0F766E"));
        assert!(delivery.contains(r#"ySplit="1""#) && delivery.contains(r#"xSplit="3""#));
        assert!(delivery.contains("<conditionalFormatting"));
        assert!(delivery.contains(r#"numberStoredAsText="1""#));
        assert!(notes.contains("475569"));
        assert!(!notes.contains("<f>") && !notes.contains("<f "));

        for xml in [&pool, &delivery, &notes] {
            assert!(xml.contains(r#"showGridLines="0""#));
            assert!(xml.contains(r#"orientation="landscape""#));
            assert!(xml.contains(r#"paperSize="9""#));
            assert!(xml.contains(r#"fitToPage="1""#));
        }
    }
}
