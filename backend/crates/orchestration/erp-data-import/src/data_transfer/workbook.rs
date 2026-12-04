use std::collections::HashMap;
use std::io::Cursor;
use std::result::Result as StdResult;
use std::time::Duration;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_sales::entity::sales_inquiry_pool::{
    DELIVERY_SHEET, INSTRUCTIONS_SHEET, POOL_DELIVERY_HEADERS_V5, POOL_SHEET, POOL_TABLE_NAME,
    PoolTemplateVersion, automatic_delivery_formula,
};
use erp_support::FileAssetExt;
use image::{DynamicImage, GrayImage, ImageFormat, RgbImage};
use persistence_core::ReadExecutor;
use rust_xlsxwriter::{
    ConditionalFormatText, ConditionalFormatTextRule, DataValidation, DocProperties, Format, FormatAlign,
    FormatBorder, Formula, Image, ObjectMovement, Table, TableColumn, TableStyle, Workbook, Worksheet,
    XlsxError,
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
    NAVY_DARK, SECTION_AMBER_BG, SECTION_AMBER_FG, SECTION_SLATE_BG, SECTION_SLATE_FG, TAB_NEUTRAL,
    TAB_PRIMARY, TAB_SECONDARY, TEXT_BODY, TEXT_LINK_HINT, TEXT_MUTED, TEXT_PRIMARY, ZEBRA_ALT_BG,
    base_format, configure_print_layout, configure_print_layout_plain, display_width_px, header_amber_format,
    ignore_number_as_text_cols, row_height_px,
};
use super::{TransferKind, TransferResult};
use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PoolExportMode {
    External,
    Internal,
}

impl PoolExportMode {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::External => "external",
            Self::Internal => "internal",
        }
    }

    const fn columns(self) -> &'static [PoolCol] {
        match self {
            Self::External => &EXTERNAL_COLS,
            Self::Internal => &INTERNAL_COLS,
        }
    }
}

pub(super) fn parse_pool_export_mode(input: &Value) -> Result<PoolExportMode> {
    match input.get("mode") {
        None | Some(Value::Null) => Ok(PoolExportMode::Internal),
        Some(Value::String(mode)) if mode == "external" => Ok(PoolExportMode::External),
        Some(Value::String(mode)) if mode == "internal" => Ok(PoolExportMode::Internal),
        Some(_) => Err(crate::errors::messages::data_transfer::export_mode_invalid()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PoolCol {
    Image,
    Name,
    Specification,
    SkuNo,
    ProductNo,
    SalesVisiblePriceGross,
    BulkPriceGross,
    MarketPrice,
    BulkMinQuantity,
    SupplierCodes,
    SupplierCount,
    ProductKind,
    BaseUnitName,
    Barcode,
    DemandQuantity,
    SalesPrice,
    DemandNote,
    InquiryHint,
    BaseUnitCode,
    DeliveryKey,
}

const INTERNAL_COLS: [PoolCol; 20] = [
    PoolCol::Image,
    PoolCol::Name,
    PoolCol::Specification,
    PoolCol::SkuNo,
    PoolCol::ProductNo,
    PoolCol::SalesVisiblePriceGross,
    PoolCol::BulkPriceGross,
    PoolCol::MarketPrice,
    PoolCol::BulkMinQuantity,
    PoolCol::SupplierCodes,
    PoolCol::SupplierCount,
    PoolCol::ProductKind,
    PoolCol::BaseUnitName,
    PoolCol::Barcode,
    PoolCol::DemandQuantity,
    PoolCol::SalesPrice,
    PoolCol::DemandNote,
    PoolCol::InquiryHint,
    PoolCol::BaseUnitCode,
    PoolCol::DeliveryKey,
];

const EXTERNAL_COLS: [PoolCol; 14] = [
    PoolCol::Image,
    PoolCol::Name,
    PoolCol::Specification,
    PoolCol::SkuNo,
    PoolCol::MarketPrice,
    PoolCol::ProductKind,
    PoolCol::BaseUnitName,
    PoolCol::Barcode,
    PoolCol::DemandQuantity,
    PoolCol::SalesPrice,
    PoolCol::DemandNote,
    PoolCol::InquiryHint,
    PoolCol::BaseUnitCode,
    PoolCol::DeliveryKey,
];

impl PoolCol {
    const fn header(self) -> &'static str {
        match self {
            Self::Image => "主图",
            Self::Name => "商品名称",
            Self::Specification => "规格",
            Self::SkuNo => "SKU 编号",
            Self::ProductNo => "SPU 编号",
            Self::SalesVisiblePriceGross => "一件代发价（含税）",
            Self::BulkPriceGross => "集采价（含税）",
            Self::MarketPrice => "市场价（含税）",
            Self::BulkMinQuantity => "集采起订量",
            Self::SupplierCodes => "供应商编号",
            Self::SupplierCount => "供应保障",
            Self::ProductKind => "商品类型",
            Self::BaseUnitName => "基础单位",
            Self::Barcode => "条码",
            Self::DemandQuantity => "需求数量",
            Self::SalesPrice => "销售价",
            Self::DemandNote => "需求备注",
            Self::InquiryHint => "询价说明",
            Self::BaseUnitCode => "单位编码",
            Self::DeliveryKey => "配送关联",
        }
    }

    const fn width_bounds(self) -> (u32, u32) {
        match self {
            Self::Image => (IMAGE_CELL_WIDTH, IMAGE_CELL_WIDTH),
            Self::Name => (200, 290),
            Self::Specification => (110, 210),
            Self::SkuNo => (140, 210),
            Self::ProductNo => (130, 200),
            Self::SalesVisiblePriceGross => (132, 168),
            Self::BulkPriceGross | Self::MarketPrice => (124, 165),
            Self::BulkMinQuantity => (102, 132),
            Self::SupplierCodes => (124, 200),
            Self::SupplierCount => (96, 124),
            Self::ProductKind => (92, 118),
            Self::BaseUnitName => (84, 108),
            Self::Barcode => (132, 185),
            Self::DemandQuantity => (112, 112),
            Self::SalesPrice => (118, 118),
            Self::DemandNote => (220, 220),
            Self::InquiryHint => (184, 210),
            Self::BaseUnitCode | Self::DeliveryKey => (100, 100),
        }
    }

    const fn is_editable(self) -> bool {
        matches!(self, Self::DemandQuantity | Self::SalesPrice | Self::DemandNote)
    }

    const fn is_hidden(self) -> bool {
        matches!(self, Self::BaseUnitCode | Self::DeliveryKey)
    }

    const fn ignores_number_as_text(self) -> bool {
        matches!(
            self,
            Self::SkuNo
                | Self::ProductNo
                | Self::SalesVisiblePriceGross
                | Self::BulkPriceGross
                | Self::MarketPrice
                | Self::BulkMinQuantity
                | Self::SupplierCodes
                | Self::Barcode
                | Self::DemandQuantity
                | Self::SalesPrice
        )
    }
}

const DELIVERY_TEXT_IGNORE_COLS_V5: &[u16] = &[1, 3, 8];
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

        let mode = parse_pool_export_mode(input)?;
        let rows = self.pool_source(input, actor).await?;
        let authorization = self.pool_authorization(mode, &rows).await?;
        let images = self.images(&rows).await?;
        let row_count = rows.len();

        let bytes = spawn_blocking(move || pool_workbook(&rows, &images, mode))
            .await
            .map_err(|_| crate::errors::messages::data_transfer::generate_failed())??;
        if bytes.len() > 5 * 1024 * 1024 {
            return Err(crate::errors::messages::data_transfer::export_file_exceeded());
        }

        let file_name = match mode {
            PoolExportMode::External => "公司商品池-对外版.xlsx",
            PoolExportMode::Internal => "公司商品池-对内版.xlsx",
        };
        let mut result = TransferResult::file(file_name.into(), XLSX_MIME, bytes, authorization)?;
        result.metadata = json!({"row_count": row_count, "mode": mode.as_str()});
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
fn pool_workbook(rows: &[Value], images: &HashMap<String, Vec<u8>>, mode: PoolExportMode) -> Result<Vec<u8>> {
    pool_book(rows, images, mode)?.save_to_buffer().map_err(xlsx)
}

fn pool_book(rows: &[Value], images: &HashMap<String, Vec<u8>>, mode: PoolExportMode) -> Result<Workbook> {
    let cols = mode.columns();
    let title = match mode {
        PoolExportMode::External => "公司商品池（对外版）",
        PoolExportMode::Internal => "公司商品池（对内版）",
    };
    let mut book = Workbook::new();
    book.set_properties(
        &DocProperties::new()
            .set_title(title)
            .set_subject(PoolTemplateVersion::CURRENT.marker())
            .set_author("公司商品池"),
    );

    let widths = measure_pool_widths(rows, cols);
    let sheet = book.add_worksheet();
    sheet.set_name(POOL_SHEET).map_err(xlsx)?;
    configure_pool_sheet(sheet, cols, &widths).map_err(xlsx)?;

    let last_visible_col = cols
        .iter()
        .rposition(|col| !col.is_hidden())
        .and_then(|idx| u16::try_from(idx).ok())
        .ok_or_else(crate::errors::messages::data_transfer::file_generate_failed)?;
    let notice = match mode {
        PoolExportMode::External => {
            "填写提示：请在右侧黄色区域填写「需求数量」以选中商品（销售价与需求备注选填），再到「配送需求」页填写收货地址和交付日期。"
        },
        PoolExportMode::Internal => {
            "内部版本（含公司参考价与供应商信息，请勿直接发送客户）：在右侧黄色区域填写「需求数量」以选中商品，再到「配送需求」页填写收货信息。"
        },
    };
    sheet.merge_range(0, 0, 0, last_visible_col, notice, &pool_notice_format()).map_err(xlsx)?;
    pool_rows(sheet, rows, images, cols)?;

    let table_cols: Vec<_> = cols
        .iter()
        .enumerate()
        .map(|(col_idx, col)| {
            TableColumn::new().set_header(col.header()).set_header_format(pool_header_format(col_idx, cols))
        })
        .collect();
    let last_col = u16::try_from(cols.len().saturating_sub(1))
        .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
    let last_row = u32::try_from(rows.len() + 1)
        .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
    sheet
        .add_table(
            1,
            0,
            last_row,
            last_col,
            &Table::new()
                .set_name(POOL_TABLE_NAME)
                .set_style(TableStyle::None)
                .set_banded_rows(false)
                .set_columns(&table_cols),
        )
        .map_err(xlsx)?;
    if !rows.is_empty() {
        let text_ignore_cols: Vec<u16> = cols
            .iter()
            .enumerate()
            .filter_map(|(idx, col)| col.ignores_number_as_text().then(|| u16::try_from(idx).ok()).flatten())
            .collect();
        ignore_number_as_text_cols(sheet, 2, last_row, &text_ignore_cols).map_err(xlsx)?;
        add_pool_input_hints(sheet, cols, last_row).map_err(xlsx)?;
    }

    delivery_sheet(&mut book, rows).map_err(xlsx)?;
    pool_notes(&mut book, mode)?;
    Ok(book)
}

fn add_pool_input_hints(sheet: &mut Worksheet, cols: &[PoolCol], last_row: u32) -> StdResult<(), XlsxError> {
    if let Some(qty_col) =
        cols.iter().position(|col| *col == PoolCol::DemandQuantity).and_then(|idx| u16::try_from(idx).ok())
    {
        let validation =
            DataValidation::new().allow_any_value().set_input_title("填写需求数量")?.set_input_message(
                "填写大于 0 的数字即选中此商品，不填表示不采购。填写后请到「配送需求」页填写收货地址。",
            )?;
        sheet.add_data_validation(2, qty_col, last_row, qty_col, &validation)?;
    }
    if let Some(price_col) =
        cols.iter().position(|col| *col == PoolCol::SalesPrice).and_then(|idx| u16::try_from(idx).ok())
    {
        let validation = DataValidation::new()
            .allow_any_value()
            .set_input_title("填写销售价（选填）")?
            .set_input_message("仅填写数字金额（元），不要加货币符号。客户填表时可留空。")?;
        sheet.add_data_validation(2, price_col, last_row, price_col, &validation)?;
    }
    Ok(())
}

fn measure_pool_widths(rows: &[Value], cols: &[PoolCol]) -> Vec<u32> {
    let mut raw_max = vec![0u32; cols.len()];
    for (i, row) in rows.iter().enumerate() {
        let values = pool_values(row, i, cols);
        for ((col_idx, col), value) in cols.iter().enumerate().zip(values.iter()) {
            if *col == PoolCol::Image || col.is_editable() || col.is_hidden() {
                continue;
            }
            let width = display_width_px(value);
            if width > raw_max[col_idx] {
                raw_max[col_idx] = width;
            }
        }
    }
    cols.iter()
        .enumerate()
        .map(|(col_idx, col)| {
            if *col == PoolCol::Image {
                IMAGE_CELL_WIDTH
            } else {
                let (min_px, max_px) = col.width_bounds();
                display_width_px(col.header()).max(raw_max[col_idx]).clamp(min_px, max_px)
            }
        })
        .collect()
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

fn pool_header_format(col_idx: usize, cols: &[PoolCol]) -> Format {
    let col = cols[col_idx];
    if col.is_editable() {
        return header_amber_format().set_num_format("@");
    }
    let first_input_col = cols.iter().position(|c| c.is_editable());
    let last_input_col = cols.iter().rposition(|c| c.is_editable());
    let last_visible_col = cols.iter().rposition(|c| !c.is_hidden());
    let left_color = if col_idx == 0 {
        BORDER_OUTER
    } else if last_input_col == Some(col_idx.saturating_sub(1)) {
        HEADER_AMBER_BORDER
    } else {
        HEADER_SLATE_BORDER
    };
    let right_color = if first_input_col == Some(col_idx + 1) {
        HEADER_AMBER_BORDER
    } else if last_visible_col == Some(col_idx) {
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

fn pool_cell_format(
    col_idx: usize,
    cols: &[PoolCol],
    is_alt: bool,
    is_last_row: bool,
    is_voucher: bool,
) -> Format {
    let col = cols[col_idx];
    if col.is_hidden() {
        return base_format().set_font_size(10).set_num_format("@");
    }
    let first_input_col = cols.iter().position(|c| c.is_editable());
    let last_input_col = cols.iter().rposition(|c| c.is_editable());
    let last_visible_col = cols.iter().rposition(|c| !c.is_hidden());

    if col.is_editable() {
        let bg = if is_alt { INPUT_BG_ODD } else { INPUT_BG_EVEN };
        let mut format = base_format()
            .set_font_size(10.5)
            .set_font_color(TEXT_PRIMARY)
            .set_background_color(bg)
            .set_align(if col == PoolCol::DemandNote { FormatAlign::Left } else { FormatAlign::Right })
            .set_indent(1)
            .set_border_top(FormatBorder::Thin)
            .set_border_top_color(INPUT_BORDER)
            .set_border_left(FormatBorder::Thin)
            .set_border_left_color(if first_input_col == Some(col_idx) {
                HEADER_AMBER_BORDER
            } else {
                INPUT_BORDER
            })
            .set_border_right(FormatBorder::Thin)
            .set_border_right_color(if last_input_col == Some(col_idx) {
                HEADER_AMBER_BORDER
            } else {
                INPUT_BORDER
            })
            .set_num_format("@");
        if is_last_row {
            format = format.set_border_bottom(FormatBorder::Medium).set_border_bottom_color(HEADER_AMBER_BG);
        } else {
            format = format.set_border_bottom(FormatBorder::Thin).set_border_bottom_color(INPUT_BORDER);
        }
        return format;
    }

    let bg = if is_alt { ZEBRA_ALT_BG } else { "FFFFFF" };
    let after_input = last_input_col == Some(col_idx.saturating_sub(1));
    let before_input = first_input_col == Some(col_idx + 1);
    let is_last_visible = last_visible_col == Some(col_idx);
    let mut format = base_format()
        .set_background_color(bg)
        .set_border_top(FormatBorder::Hair)
        .set_border_top_color(BORDER_LIGHT)
        .set_border_left(if col_idx == 0 || after_input { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_left_color(if col_idx == 0 {
            BORDER_OUTER
        } else if after_input {
            HEADER_AMBER_BORDER
        } else {
            BORDER_LIGHT
        })
        .set_border_right(if before_input || is_last_visible {
            FormatBorder::Thin
        } else {
            FormatBorder::Hair
        })
        .set_border_right_color(if before_input {
            HEADER_AMBER_BORDER
        } else if is_last_visible {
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
        PoolCol::Image => format.set_font_size(10).set_font_color(TEXT_MUTED).set_align(FormatAlign::Center),
        PoolCol::Name => format
            .set_font_size(10.5)
            .set_bold()
            .set_font_color(TEXT_PRIMARY)
            .set_align(FormatAlign::Left)
            .set_indent(1),
        PoolCol::SalesVisiblePriceGross | PoolCol::BulkPriceGross => format
            .set_font_size(10)
            .set_bold()
            .set_font_color(TEXT_PRIMARY)
            .set_align(FormatAlign::Right)
            .set_indent(1),
        PoolCol::MarketPrice | PoolCol::BulkMinQuantity => {
            format.set_font_size(10).set_font_color(TEXT_BODY).set_align(FormatAlign::Right).set_indent(1)
        },
        PoolCol::SupplierCount | PoolCol::ProductKind | PoolCol::BaseUnitName => {
            format.set_font_size(10).set_font_color(TEXT_BODY).set_align(FormatAlign::Center)
        },
        PoolCol::SkuNo | PoolCol::ProductNo | PoolCol::SupplierCodes | PoolCol::Barcode => {
            format.set_font_size(10).set_font_color(TEXT_MUTED).set_align(FormatAlign::Left).set_indent(1)
        },
        PoolCol::InquiryHint => format
            .set_font_size(9.5)
            .set_font_color(if is_voucher { TEXT_MUTED } else { TEXT_LINK_HINT })
            .set_align(FormatAlign::Left)
            .set_indent(1),
        _ => format.set_font_size(10).set_font_color(TEXT_BODY).set_align(FormatAlign::Left).set_indent(1),
    }
}

fn configure_pool_sheet(sheet: &mut Worksheet, cols: &[PoolCol], widths: &[u32]) -> StdResult<(), XlsxError> {
    sheet.set_screen_gridlines(false).set_tab_color(TAB_PRIMARY);
    sheet.set_freeze_panes(2, 2)?;
    configure_print_layout(sheet, 1, 1)?;
    sheet.set_row_height(0, 30.0)?;
    sheet.set_row_height(1, 30.0)?;
    for (col_idx, (&col, &width)) in cols.iter().zip(widths.iter()).enumerate() {
        let col_u16 = u16::try_from(col_idx).map_err(|_| {
            XlsxError::ParameterError(
                crate::errors::messages::data_transfer::WRITE_ROW_PARAMETER_ERROR.into(),
            )
        })?;
        sheet.set_column_width_pixels(col_u16, width)?;
        if col.is_hidden() {
            sheet.set_column_hidden(col_u16)?;
        }
    }
    Ok(())
}

fn delivery_sheet(book: &mut Workbook, rows: &[Value]) -> StdResult<(), XlsxError> {
    let sheet = book.add_worksheet();
    sheet.set_name(DELIVERY_SHEET)?.set_screen_gridlines(false).set_tab_color(TAB_SECONDARY);
    sheet.set_freeze_panes(2, 2)?;
    configure_print_layout(sheet, 0, 1)?;
    configure_delivery_sheet(sheet)?;
    for col in 12u16..=15 {
        sheet.set_column_hidden(col)?;
    }
    delivery_colors(sheet)?;

    let last_active_index = rows.iter().rposition(|row| row["product_kind"] != "VOUCHER");
    let mut active_pos = 0usize;
    let mut delivery_row = 2u32;
    let mut last_active_row = 0u32;

    for (i, row) in rows.iter().enumerate() {
        if row["product_kind"] == "VOUCHER" {
            continue;
        }
        let is_alt = active_pos % 2 == 1;
        let is_last = last_active_index == Some(i);
        active_pos += 1;
        last_active_row = delivery_row;

        sheet.set_row_height(delivery_row, 32.0)?;
        for col in [2u16, 3, 4, 5, 6, 7, 9, 10] {
            sheet.write_blank(delivery_row, col, &delivery_cell_format(usize::from(col), is_alt, is_last))?;
        }
        quantity_checks(sheet, delivery_row, is_alt, is_last)?;
        for (col, field) in [(0u16, "商品名称"), (1, "SKU 编号"), (8, "需求数量")] {
            let formula = automatic_delivery_formula(&format!("line-{}", i + 1), field);
            sheet.write_formula_with_format(
                delivery_row,
                col,
                Formula::new(formula).set_result(""),
                &delivery_cell_format(usize::from(col), is_alt, is_last),
            )?;
        }
        delivery_row = delivery_row.checked_add(1).ok_or_else(|| {
            XlsxError::ParameterError(
                crate::errors::messages::data_transfer::DELIVERY_SHEET_PARAMETER_ERROR.into(),
            )
        })?;
    }
    if last_active_row >= 2 {
        ignore_number_as_text_cols(sheet, 2, last_active_row, DELIVERY_TEXT_IGNORE_COLS_V5)?;
        add_delivery_input_hints(sheet, last_active_row)?;
    }
    Ok(())
}

fn add_delivery_input_hints(sheet: &mut Worksheet, last_row: u32) -> StdResult<(), XlsxError> {
    let hints: [(u16, &str, &str); 4] = [
        (
            2,
            "一地址填一行",
            "每个商品默认 1 行。寄往多个地址时，请复制整行到末尾，分别填写收件人并拆分「配送数量」。",
        ),
        (
            8,
            "本地址配送数量",
            "默认等于总需求数量，单地址无需修改。多地址拆单时改为本地址实际数量，确保右侧「数量核对」显示「✓ 已配齐」。",
        ),
        (9, "填写交付日期", "格式：YYYY-MM-DD（例如 2027-01-15）。"),
        (10, "填写交付条件（选填）", "如：工作日配送、送货上门、需预约卸货等，可留空。"),
    ];
    for (col, title, message) in hints {
        let validation =
            DataValidation::new().allow_any_value().set_input_title(title)?.set_input_message(message)?;
        sheet.add_data_validation(2, col, last_row, col, &validation)?;
    }
    Ok(())
}

fn delivery_column_default_format(col: usize) -> Format {
    let mut format = base_format().set_font_size(10).set_font_color(TEXT_BODY);
    format = match col {
        0 => format.set_bold().set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Left).set_indent(1),
        1 => format.set_font_color(TEXT_MUTED).set_align(FormatAlign::Left).set_indent(1),
        8 => format.set_align(FormatAlign::Right).set_indent(1),
        9 | 11 => format.set_align(FormatAlign::Center),
        _ => format.set_align(FormatAlign::Left).set_indent(1),
    };
    if col == 11 { format.set_num_format("General") } else { format.set_num_format("@") }
}

fn delivery_cell_format(col: usize, is_alt: bool, is_last_row: bool) -> Format {
    if col >= 12 {
        return base_format().set_font_size(10);
    }
    let is_editable = (2..=10).contains(&col);
    if is_editable {
        let bg = if is_alt { INPUT_BG_ODD } else { INPUT_BG_EVEN };
        let mut format = base_format()
            .set_font_size(10)
            .set_font_color(TEXT_PRIMARY)
            .set_background_color(bg)
            .set_border_top(FormatBorder::Thin)
            .set_border_top_color(INPUT_BORDER)
            .set_border_left(FormatBorder::Thin)
            .set_border_left_color(if col == 2 { HEADER_AMBER_BORDER } else { INPUT_BORDER })
            .set_border_right(FormatBorder::Thin)
            .set_border_right_color(if col == 10 { HEADER_AMBER_BORDER } else { INPUT_BORDER })
            .set_num_format("@");
        if is_last_row {
            format = format.set_border_bottom(FormatBorder::Medium).set_border_bottom_color(HEADER_AMBER_BG);
        } else {
            format = format.set_border_bottom(FormatBorder::Thin).set_border_bottom_color(INPUT_BORDER);
        }
        return match col {
            8 => format.set_bold().set_align(FormatAlign::Right).set_indent(1),
            9 => format.set_align(FormatAlign::Center),
            _ => format.set_align(FormatAlign::Left).set_indent(1),
        };
    }

    let bg = if col == 11 {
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
        .set_border_left(if col == 0 || col == 11 { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_left_color(if col == 0 {
            BORDER_OUTER
        } else if col == 11 {
            HEADER_AMBER_BORDER
        } else {
            BORDER_LIGHT
        })
        .set_border_right(if col == 1 || col == 11 { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_right_color(if col == 1 {
            HEADER_AMBER_BORDER
        } else if col == 11 {
            BORDER_OUTER
        } else {
            BORDER_LIGHT
        });

    format = match col {
        0 => format.set_bold().set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Left).set_indent(1),
        1 => format.set_font_color(TEXT_MUTED).set_align(FormatAlign::Left).set_indent(1),
        11 => format.set_bold().set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Center),
        _ => format.set_font_color(TEXT_BODY).set_align(FormatAlign::Left).set_indent(1),
    };
    if col == 11 { format.set_num_format("General") } else { format.set_num_format("@") }
}

fn delivery_banner_format(bg: &str, fg: &str, left_color: &str, right_color: &str) -> Format {
    base_format()
        .set_font_size(9.5)
        .set_bold()
        .set_font_color(fg)
        .set_background_color(bg)
        .set_align(FormatAlign::Center)
        .set_border_top(FormatBorder::Medium)
        .set_border_top_color(NAVY_DARK)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_bottom_color(BANNER_BORDER)
        .set_border_left(FormatBorder::Thin)
        .set_border_left_color(left_color)
        .set_border_right(FormatBorder::Thin)
        .set_border_right_color(right_color)
        .set_num_format("@")
}

fn delivery_header_slate_format(col_idx: usize) -> Format {
    let left_color = if col_idx == 0 {
        BORDER_OUTER
    } else if col_idx == 11 {
        HEADER_AMBER_BORDER
    } else {
        HEADER_SLATE_BORDER
    };
    let right_color = if col_idx == 1 {
        HEADER_AMBER_BORDER
    } else if col_idx == 11 {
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

fn configure_delivery_sheet(sheet: &mut Worksheet) -> StdResult<(), XlsxError> {
    let headers = POOL_DELIVERY_HEADERS_V5
        .iter()
        .chain(PoolTemplateVersion::CURRENT.check_headers())
        .copied()
        .collect::<Vec<_>>();
    let widths_px: [u32; 16] = [230, 160, 116, 148, 104, 104, 104, 270, 116, 136, 185, 220, 90, 90, 90, 110];
    sheet.set_row_height(0, 28.0)?;
    sheet.set_row_height(1, 30.0)?;

    sheet.merge_range(
        0,
        0,
        0,
        1,
        "① 自动带出（无需填写）",
        &delivery_banner_format(SECTION_SLATE_BG, SECTION_SLATE_FG, BORDER_OUTER, HEADER_AMBER_BORDER),
    )?;
    sheet.merge_range(
        0,
        2,
        0,
        10,
        "② 请填写配送信息（一地址一行；单地址无需改数量，多地址请复制整行拆分数量）",
        &delivery_banner_format(SECTION_AMBER_BG, SECTION_AMBER_FG, HEADER_AMBER_BORDER, HEADER_AMBER_BORDER),
    )?;
    sheet.write_string_with_format(
        0,
        11,
        "③ 自动核对",
        &delivery_banner_format(SECTION_SLATE_BG, SECTION_SLATE_FG, HEADER_AMBER_BORDER, BORDER_OUTER),
    )?;

    for (col_idx, &width) in widths_px.iter().enumerate() {
        let col = u16::try_from(col_idx).map_err(|_| {
            XlsxError::ParameterError(
                crate::errors::messages::data_transfer::WRITE_ROW_PARAMETER_ERROR.into(),
            )
        })?;
        sheet.set_column_width_pixels(col, width)?;
        if col_idx < 12 {
            sheet.set_column_format(col, &delivery_column_default_format(col_idx))?;
            let header_fmt = if (2..=10).contains(&col_idx) {
                header_amber_format().set_num_format("@")
            } else {
                delivery_header_slate_format(col_idx)
            };
            sheet.write_string_with_format(1, col, headers[col_idx], &header_fmt)?;
        } else {
            sheet.write_string_with_format(1, col, headers[col_idx], &base_format().set_num_format("@"))?;
        }
    }
    Ok(())
}

fn delivery_colors(sheet: &mut Worksheet) -> StdResult<(), XlsxError> {
    for (label, bg, fg) in [
        ("已配齐", BADGE_SUCCESS_BG, BADGE_SUCCESS_FG),
        ("还差", BADGE_WARNING_BG, BADGE_WARNING_FG),
        ("超出", BADGE_DANGER_BG, BADGE_DANGER_FG),
        ("有误", BADGE_DANGER_BG, BADGE_DANGER_FG),
    ] {
        let rule = ConditionalFormatText::new()
            .set_rule(ConditionalFormatTextRule::Contains(label.into()))
            .set_format(Format::new().set_bold().set_background_color(bg).set_font_color(fg));
        sheet.add_conditional_format(2, 11, 9999, 11, &rule)?;
    }
    Ok(())
}

fn quantity_checks(sheet: &mut Worksheet, row: u32, is_alt: bool, is_last: bool) -> StdResult<(), XlsxError> {
    let n = row + 1;
    let sku_criterion =
        format!("SUBSTITUTE(SUBSTITUTE(SUBSTITUTE(B{n},\"~\",\"~~\"),\"*\",\"~*\"),\"?\",\"~?\")");
    let key_criterion =
        format!("SUBSTITUTE(SUBSTITUTE(SUBSTITUTE(P{n},\"~\",\"~~\"),\"*\",\"~*\"),\"?\",\"~?\")");
    let formulas = [
        format!(
            "IF(B{n}=\"\",\"\",IF(COUNTIFS($P$3:$P$10000,{key_criterion},$O$3:$O$10000,\"数量格式错误\")>0,\"数量格式有误\",IFERROR(IF(VALUE(M{n})<=0,\"需求数量有误\",IF(ROUND(VALUE(M{n})-N{n},6)=0,\"✓ 已配齐（共 \"&VALUE(M{n})&\"）\",IF(ROUND(VALUE(M{n})-N{n},6)>0,\"还差 \"&ROUND(VALUE(M{n})-N{n},6)&\"（已填 \"&N{n}&\" / 共需 \"&VALUE(M{n})&\"）\",\"超出 \"&ROUND(N{n}-VALUE(M{n}),6)&\"（已填 \"&N{n}&\" / 共需 \"&VALUE(M{n})&\"）\"))),\"数量格式有误\")))"
        ),
        format!(
            "IF(B{n}=\"\",\"\",INDEX(InquirySelection[需求数量],MATCH({sku_criterion},InquirySelection[SKU 编号],0)))"
        ),
        format!("IF(B{n}=\"\",\"\",ROUND(SUMIF($P$3:$P$10000,{key_criterion},$O$3:$O$10000),6))"),
        format!(
            "IF(I{n}=\"\",0,IFERROR(IF(AND(VALUE(I{n})>0,ROUND(VALUE(I{n}),6)=VALUE(I{n})),VALUE(I{n}),\"数量格式错误\"),\"数量格式错误\"))"
        ),
        format!("IF(B{n}=\"\",\"\",\"sku:\"&B{n})"),
    ];
    for (i, formula) in formulas.iter().enumerate() {
        let col_idx = i + 11;
        let col = u16::try_from(col_idx).map_err(|_| {
            XlsxError::ParameterError(
                crate::errors::messages::data_transfer::WRITE_ROW_PARAMETER_ERROR.into(),
            )
        })?;
        if col_idx == 11 {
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

fn pool_rows(
    sheet: &mut Worksheet,
    rows: &[Value],
    images: &HashMap<String, Vec<u8>>,
    cols: &[PoolCol],
) -> Result<()> {
    let last_idx = rows.len().saturating_sub(1);
    for (i, row) in rows.iter().enumerate() {
        let n = u32::try_from(i + 2)
            .map_err(|_| crate::errors::messages::data_transfer::product_quantity_invalid())?;
        let is_alt = i % 2 == 1;
        let is_last = i == last_idx;
        let is_voucher = row["product_kind"] == "VOUCHER";
        let image = row["main_image_asset_id"].as_str().and_then(|id| images.get(id));
        let mut values = pool_values(row, i, cols);
        if image.is_some() {
            values[0].clear();
        }

        for (col_idx, value) in values.iter().enumerate() {
            let column = u16::try_from(col_idx)
                .map_err(|_| crate::errors::messages::data_transfer::pool_rows_invalid())?;
            let fmt = pool_cell_format(col_idx, cols, is_alt, is_last, is_voucher);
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

fn pool_notes(book: &mut Workbook, mode: PoolExportMode) -> Result<()> {
    let notes = book.add_worksheet();
    notes.set_name(INSTRUCTIONS_SHEET).map_err(xlsx)?.set_screen_gridlines(false).set_tab_color(TAB_NEUTRAL);
    configure_print_layout_plain(notes).map_err(xlsx)?;

    let col_widths = [164u32, 660];
    notes.set_column_width_pixels(0, col_widths[0]).map_err(xlsx)?;
    notes.set_column_width_pixels(1, col_widths[1]).map_err(xlsx)?;

    let version_note = match mode {
        PoolExportMode::External => "对外版：已剔除内部参考价与供应商信息，可直接发给客户填写后导回系统。",
        PoolExportMode::Internal => {
            "对内版：包含公司参考价与供应商信息，仅供内部选品与填报，请勿直接发送客户。"
        },
    };
    let items = [
        ("模板版本", PoolTemplateVersion::CURRENT.marker()),
        ("适用版本", version_note),
        (
            "第一步：选品",
            "在「选品」页右侧黄色区域填写「需求数量」即选中商品（销售价和需求备注选填）；未填数量不会导入，卡券不参与询价。",
        ),
        (
            "第二步：填配送",
            "切到「配送需求」页：黄色区域填写收件人、电话、省市区县、详细地址、配送数量和交付日期（YYYY-MM-DD）；蓝灰列自动带出，无需填写。",
        ),
        (
            "多地址拆单",
            "只发 1 个地址无需修改「配送数量」；若需发往多个地址，请复制该商品整行到表末，分别填写地址并把每行的「配送数量」改为实际分配值，直到右侧「数量核对」显示「✓ 已配齐」。",
        ),
        ("注意事项", "请勿修改表头名称、隐藏列及本页「模板版本」，请勿在单元格中使用自定义公式。"),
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

fn pool_values(row: &Value, i: usize, cols: &[PoolCol]) -> Vec<String> {
    let is_voucher = row["product_kind"] == "VOUCHER";
    cols.iter()
        .map(|col| match col {
            PoolCol::Image => "暂无图片".into(),
            PoolCol::Name => text(row, "name"),
            PoolCol::Specification => text(row, "specification"),
            PoolCol::SkuNo => text(row, "sku_no"),
            PoolCol::ProductNo => text(row, "product_no"),
            PoolCol::SalesVisiblePriceGross => text(row, "sales_visible_price_gross"),
            PoolCol::BulkPriceGross => text(row, "bulk_price_gross"),
            PoolCol::MarketPrice => text(row, "market_price"),
            PoolCol::BulkMinQuantity => text(row, "bulk_min_quantity"),
            PoolCol::SupplierCodes => row["supplier_codes"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("、"))
                .unwrap_or_default(),
            PoolCol::SupplierCount => format!("{} 家可供", row["supplier_count"]),
            PoolCol::ProductKind => match row["product_kind"].as_str() {
                Some("PHYSICAL") => "实物商品",
                Some("VOUCHER") => "卡券",
                Some("VIRTUAL") => "虚拟商品",
                Some("OFFLINE_SERVICE") => "线下服务",
                _ => "未知类型",
            }
            .into(),
            PoolCol::BaseUnitName => text(row, "base_unit_name"),
            PoolCol::Barcode => text(row, "barcode"),
            PoolCol::DemandQuantity | PoolCol::SalesPrice | PoolCol::DemandNote => String::new(),
            PoolCol::InquiryHint => {
                if is_voucher { "卡券不适用销售询价" } else { "填写需求数量后参与询价" }.into()
            },
            PoolCol::BaseUnitCode => text(row, "base_unit_code"),
            PoolCol::DeliveryKey => format!("line-{}", i + 1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use erp_sales::entity::sales_inquiry_pool::{POOL_EXTERNAL_HEADERS, POOL_HEADERS};
    use zip::write::SimpleFileOptions;
    use zip::{ZipArchive, ZipWriter};

    use super::*;
    use crate::sales_inquiry_import::parse;

    #[test]
    fn pool_column_layouts_match_domain_contract_headers() {
        assert_eq!(INTERNAL_COLS.iter().map(|col| col.header()).collect::<Vec<_>>(), POOL_HEADERS);
        assert_eq!(EXTERNAL_COLS.iter().map(|col| col.header()).collect::<Vec<_>>(), POOL_EXTERNAL_HEADERS);
    }

    #[test]
    fn generated_pool_v5_roundtrips_through_real_inquiry_parser_for_both_modes() {
        let row = json!({"name":"礼盒","sku_no":"001-A*","product_no":"P1","specification":"红","sales_visible_price_gross":"123456.1234","bulk_price_gross":"99.00","market_price":"199.00","bulk_min_quantity":"10","base_unit_code":"BOX","base_unit_name":"盒","product_kind":"PHYSICAL","supplier_count":1,"supplier_codes":["S1"]});
        for mode in [PoolExportMode::External, PoolExportMode::Internal] {
            let bytes = pool_workbook(std::slice::from_ref(&row), &HashMap::new(), mode).unwrap();
            let parsed = parse::parse(&bytes).unwrap();
            assert!(parsed.errors.is_empty(), "{mode:?}: {:?}", parsed.errors);
            assert_eq!(parsed.product_sheet, "选品");
            assert!(parsed.automatic_delivery);
        }
    }

    #[test]
    fn external_export_omits_all_internal_headers_and_values_from_workbook_xml() {
        let row = json!({
            "name": "对外礼盒",
            "sku_no": "EXT-001",
            "product_no": "SECRET-SPU-999",
            "specification": "标准",
            "sales_visible_price_gross": "77.77",
            "bulk_price_gross": "66.66",
            "market_price": "199.00",
            "bulk_min_quantity": "88",
            "base_unit_code": "BOX",
            "base_unit_name": "盒",
            "product_kind": "PHYSICAL",
            "supplier_count": 3,
            "supplier_codes": ["SECRET-SUP-A", "SECRET-SUP-B"]
        });
        let bytes = pool_workbook(&[row], &HashMap::new(), PoolExportMode::External).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut all_xml = String::new();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).unwrap();
            if file.name().unwrap().ends_with(".xml") {
                let mut text = String::new();
                file.read_to_string(&mut text).unwrap();
                all_xml.push_str(&text);
            }
        }
        for forbidden in [
            "一件代发价（含税）",
            "集采价（含税）",
            "集采起订量",
            "供应商编号",
            "供应保障",
            "SPU 编号",
            "SECRET-SPU-999",
            "77.77",
            "66.66",
            "SECRET-SUP-A",
            "SECRET-SUP-B",
            "3 家可供",
        ] {
            assert!(!all_xml.contains(forbidden), "external workbook leaked {forbidden}");
        }
        for expected in ["市场价（含税）", "199.00", "销售价", "数量核对"] {
            assert!(all_xml.contains(expected), "external workbook missing {expected}");
        }
    }

    fn filled_pool_bytes(mode: PoolExportMode) -> Vec<u8> {
        let rows = [
            json!({"name":"=1+1 礼盒","sku_no":"001-A*","product_no":"000-SPU","specification":"红","sales_visible_price_gross":"999.9999","bulk_price_gross":"888.8888","market_price":"1299.00","base_unit_code":"BOX","base_unit_name":"盒","product_kind":"PHYSICAL","supplier_count":1,"supplier_codes":["private-supplier"]}),
            json!({"name":"未选商品","sku_no":"002","product_no":"P2","base_unit_code":"PCS","product_kind":"PHYSICAL","supplier_count":0}),
        ];
        let cols = mode.columns();
        let qty_col =
            u16::try_from(cols.iter().position(|c| *c == PoolCol::DemandQuantity).unwrap()).unwrap();
        let price_col = u16::try_from(cols.iter().position(|c| *c == PoolCol::SalesPrice).unwrap()).unwrap();
        let note_col = u16::try_from(cols.iter().position(|c| *c == PoolCol::DemandNote).unwrap()).unwrap();

        let mut book = pool_book(&rows, &HashMap::new(), mode).unwrap();
        let sheet = book.worksheet_from_name(POOL_SHEET).unwrap();
        for (column, value) in [(qty_col, "2.500001"), (price_col, "12.5001"), (note_col, "客户填写备注")]
        {
            sheet.write_string(2, column, value).unwrap();
        }

        let sheet = book.worksheet_from_name(DELIVERY_SHEET).unwrap();
        for (column, value) in [
            (2, "张三"),
            (3, "0013800000000"),
            (4, "广东省"),
            (5, "深圳市"),
            (6, "南山区"),
            (7, "科技园 001 号"),
            (9, "2027-01-02"),
            (10, "工作日配送"),
        ] {
            sheet.write_string(2, column, value).unwrap();
        }
        book.save_to_buffer().unwrap()
    }

    fn replace_shared_text(bytes: Vec<u8>, from: &str, to: &str) -> Vec<u8> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).unwrap();
            let name = file.name().unwrap().into_owned();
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
        for mode in [PoolExportMode::External, PoolExportMode::Internal] {
            let parsed = parse::parse(&filled_pool_bytes(mode)).unwrap();
            assert!(parsed.errors.is_empty(), "{mode:?}: {:?}", parsed.errors);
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
    }

    #[test]
    fn voucher_between_physical_items_leaves_no_blank_gap_row_on_delivery_sheet() {
        let rows = [
            json!({"name":"商品一","sku_no":"SKU-1","base_unit_code":"PCS","product_kind":"PHYSICAL"}),
            json!({"name":"卡券","sku_no":"SKU-V","base_unit_code":"PCS","product_kind":"VOUCHER"}),
            json!({"name":"商品二","sku_no":"SKU-2","base_unit_code":"PCS","product_kind":"PHYSICAL"}),
        ];
        let mut book = pool_book(&rows, &HashMap::new(), PoolExportMode::External).unwrap();
        let qty_col =
            u16::try_from(EXTERNAL_COLS.iter().position(|c| *c == PoolCol::DemandQuantity).unwrap()).unwrap();
        {
            let sheet = book.worksheet_from_name(POOL_SHEET).unwrap();
            sheet.write_string(4, qty_col, "5").unwrap();
        }
        {
            let delivery = book.worksheet_from_name(DELIVERY_SHEET).unwrap();
            delivery.write_string(3, 2, "收件人二").unwrap();
        }
        let parsed = parse::parse(&book.save_to_buffer().unwrap()).unwrap();
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(parsed.products.len(), 1);
        assert_eq!(parsed.deliveries.len(), 1);
        assert_eq!(parsed.deliveries[0].number, 4);
        assert_eq!(parsed.deliveries[0].cells[0].value, "SKU-2");
        assert_eq!(parsed.deliveries[0].cells[1].value, "收件人二");
        assert_eq!(parsed.deliveries[0].cells[7].value, "5");
    }

    #[test]
    fn filled_export_accepts_legacy_price_header_and_rejects_both_price_names() {
        let bytes = filled_pool_bytes(PoolExportMode::Internal);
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
            let bytes = pool_workbook(
                &[row],
                &HashMap::from([("image".into(), image.into_inner())]),
                PoolExportMode::External,
            )
            .unwrap();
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
        assert!(
            pool_workbook(
                &[row],
                &HashMap::from([("broken".into(), vec![1, 2, 3])]),
                PoolExportMode::Internal,
            )
            .is_err()
        );
    }

    #[test]
    fn pool_workbook_applies_executive_slate_and_amber_styling_across_all_sheets() {
        let rows = [
            json!({"name":"礼盒甲","sku_no":"00123","product_no":"000-SPU","specification":"标准装","sales_visible_price_gross":"128.00","bulk_price_gross":"98.50","market_price":"168.00","bulk_min_quantity":"10","barcode":"6922208443271","base_unit_code":"BOX","base_unit_name":"盒","product_kind":"PHYSICAL","supplier_count":2,"supplier_codes":["001","002"]}),
            json!({"name":"电子卡券","sku_no":"00456","product_no":"001-SPU","base_unit_code":"PCS","base_unit_name":"张","product_kind":"VOUCHER","supplier_count":1,"supplier_codes":["003"]}),
        ];
        let bytes = pool_workbook(&rows, &HashMap::new(), PoolExportMode::Internal).unwrap();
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

        let shared = xml_entry("xl/sharedStrings.xml");
        assert!(shared.contains("数量核对"));
        assert!(!shared.contains("已分配数量"));
        assert!(!shared.contains("剩余数量"));

        let pool = xml_entry("xl/worksheets/sheet1.xml");
        let delivery = xml_entry("xl/worksheets/sheet2.xml");
        let notes = xml_entry("xl/worksheets/sheet3.xml");

        assert!(pool.contains("1E3A5F"));
        assert!(pool.contains(r#"ySplit="2""#) && pool.contains(r#"xSplit="2""#));
        assert!(pool.contains(r#"numberStoredAsText="1""#));
        assert!(pool.contains("<dataValidations"));
        assert!(delivery.contains("0F766E"));
        assert!(delivery.contains(r#"ySplit="2""#) && delivery.contains(r#"xSplit="2""#));
        assert!(delivery.contains("<conditionalFormatting"));
        assert!(delivery.contains("<dataValidations"));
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
