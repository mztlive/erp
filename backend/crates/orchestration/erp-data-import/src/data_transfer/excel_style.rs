use std::result::Result as StdResult;

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, IgnoreError, Worksheet, XlsxError};

pub(super) const FONT_NAME: &str = "微软雅黑";

pub(super) const NAVY_DARK: &str = "1E3A5F";
pub(super) const HEADER_SLATE_BG: &str = "243B53";
pub(super) const HEADER_SLATE_BORDER: &str = "3E5C76";
pub(super) const HEADER_AMBER_BG: &str = "B45309";
pub(super) const HEADER_AMBER_BORDER: &str = "D97706";
pub(super) const SECTION_SLATE_BG: &str = "E8EEF5";
pub(super) const SECTION_SLATE_FG: &str = "1E3A5F";
pub(super) const SECTION_AMBER_BG: &str = "FDE68A";
pub(super) const SECTION_AMBER_FG: &str = "92400E";
pub(super) const BANNER_META_BG: &str = "F8FAFC";
pub(super) const BANNER_BORDER: &str = "CBD5E1";
pub(super) const ZEBRA_ALT_BG: &str = "F8FAFC";
pub(super) const GROUP_ALT_BG: &str = "F3F6FA";
pub(super) const INPUT_BG_EVEN: &str = "FFFBEB";
pub(super) const INPUT_BG_ODD: &str = "FEF6D8";
pub(super) const INPUT_BORDER: &str = "E5C97B";
pub(super) const TEXT_PRIMARY: &str = "0F172A";
pub(super) const TEXT_BODY: &str = "334155";
pub(super) const TEXT_MUTED: &str = "64748B";
pub(super) const TEXT_LINK_HINT: &str = "2B6CB0";
pub(super) const BORDER_LIGHT: &str = "E2E8F0";
pub(super) const BORDER_GROUP: &str = "94A3B8";
pub(super) const BORDER_OUTER: &str = "CBD5E1";

pub(super) const TAB_PRIMARY: &str = NAVY_DARK;
pub(super) const TAB_SECONDARY: &str = "0F766E";
pub(super) const TAB_NEUTRAL: &str = "475569";

pub(super) const BADGE_SUCCESS_BG: &str = "DCFCE7";
pub(super) const BADGE_SUCCESS_FG: &str = "166534";
pub(super) const BADGE_WARNING_BG: &str = "FEF3C7";
pub(super) const BADGE_WARNING_FG: &str = "92400E";
pub(super) const BADGE_DANGER_BG: &str = "FEE2E2";
pub(super) const BADGE_DANGER_FG: &str = "991B1B";

#[derive(Clone, Copy)]
pub(super) enum CellTone {
    PrimaryBold,
    Primary,
    Body,
    Muted,
    LinkHint,
}

#[derive(Clone, Copy)]
pub(super) enum CellAlign {
    Left,
    Center,
    Right,
}

pub(super) fn display_width_px(text: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }
    text.lines()
        .map(|line| {
            let content_px: u32 = line.chars().map(|ch| if ch.is_ascii() { 9 } else { 15 }).sum();
            content_px + 26
        })
        .max()
        .unwrap_or(0)
}

pub(super) fn adaptive_width(header: &str, values: &[String], min_px: u32, max_px: u32) -> u32 {
    let content_max = values.iter().map(|v| display_width_px(v)).max().unwrap_or(0);
    display_width_px(header).max(content_max).clamp(min_px, max_px)
}

pub(super) fn wrapped_lines(text: &str, col_width_px: u32) -> u32 {
    if text.is_empty() {
        return 0;
    }
    let inner = col_width_px.saturating_sub(24).max(24);
    text.split('\n')
        .map(|paragraph| {
            let line_px: u32 = paragraph.chars().map(|ch| if ch.is_ascii() { 9 } else { 15 }).sum();
            line_px.div_ceil(inner).max(1)
        })
        .sum()
}

pub(super) fn row_height_px(
    cells: &[&str],
    widths: &[u32],
    min_height: u32,
    line_height: u32,
    pad_y: u32,
    max_height: u32,
) -> u32 {
    let lines = cells
        .iter()
        .zip(widths.iter())
        .map(|(text, width)| wrapped_lines(text, *width))
        .max()
        .unwrap_or(1)
        .max(1);
    (lines * line_height + pad_y).clamp(min_height, max_height)
}

pub(super) fn exact_excel_number(raw: &str) -> Option<(f64, u32)> {
    let normalized = raw.trim().parse::<Decimal>().ok()?.normalize();
    if normalized.mantissa().unsigned_abs() >= 1_000_000_000_000_000 {
        return None;
    }
    let number = normalized.to_f64()?;
    if !number.is_finite() {
        return None;
    }
    let roundtrip = number.to_string().parse::<Decimal>().ok()?.normalize();
    if roundtrip != normalized {
        return None;
    }
    Some((number, normalized.scale()))
}

pub(super) fn quantity_num_format(scale: u32) -> &'static str {
    match scale {
        0 => "#,##0",
        1 => "#,##0.0",
        2 => "#,##0.00",
        3 => "#,##0.000",
        4 => "#,##0.0000",
        5 => "#,##0.00000",
        6 => "#,##0.000000",
        _ => "General",
    }
}

pub(super) fn base_format() -> Format {
    Format::new().set_font_name(FONT_NAME).set_align(FormatAlign::VerticalCenter).set_text_wrap()
}

pub(super) fn header_slate_format(is_first: bool, is_last: bool) -> Format {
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
        .set_border_left_color(if is_first { BORDER_OUTER } else { HEADER_SLATE_BORDER })
        .set_border_right(FormatBorder::Thin)
        .set_border_right_color(if is_last { BORDER_OUTER } else { HEADER_SLATE_BORDER })
}

pub(super) fn header_amber_format() -> Format {
    base_format()
        .set_font_size(10.5)
        .set_bold()
        .set_font_color("FFFFFF")
        .set_background_color(HEADER_AMBER_BG)
        .set_align(FormatAlign::Center)
        .set_border(FormatBorder::Thin)
        .set_border_color(HEADER_AMBER_BORDER)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn data_cell_format(
    tone: CellTone,
    align: CellAlign,
    is_alt: bool,
    is_group_start: bool,
    is_first_col: bool,
    is_last_col: bool,
    is_last_row: bool,
    num_format: Option<&str>,
) -> Format {
    let bg = if is_alt { ZEBRA_ALT_BG } else { "FFFFFF" };
    let mut format = base_format()
        .set_font_size(10)
        .set_background_color(bg)
        .set_border_top(if is_group_start { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_top_color(if is_group_start { BORDER_GROUP } else { BORDER_LIGHT })
        .set_border_bottom(if is_last_row { FormatBorder::Medium } else { FormatBorder::Hair })
        .set_border_bottom_color(if is_last_row { HEADER_SLATE_BG } else { BORDER_LIGHT })
        .set_border_left(if is_first_col { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_left_color(if is_first_col { BORDER_OUTER } else { BORDER_LIGHT })
        .set_border_right(if is_last_col { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_right_color(if is_last_col { BORDER_OUTER } else { BORDER_LIGHT });

    format = match tone {
        CellTone::PrimaryBold => format.set_bold().set_font_color(TEXT_PRIMARY),
        CellTone::Primary => format.set_font_color(TEXT_PRIMARY),
        CellTone::Body => format.set_font_color(TEXT_BODY),
        CellTone::Muted => format.set_font_color(TEXT_MUTED),
        CellTone::LinkHint => format.set_font_color(TEXT_LINK_HINT),
    };

    format = match align {
        CellAlign::Left => format.set_align(FormatAlign::Left).set_indent(1),
        CellAlign::Center => format.set_align(FormatAlign::Center),
        CellAlign::Right => format.set_align(FormatAlign::Right).set_indent(1),
    };

    format.set_num_format(num_format.unwrap_or("@"))
}

pub(super) fn configure_print_layout(
    sheet: &mut Worksheet,
    repeat_first_row: u32,
    repeat_last_row: u32,
) -> StdResult<(), XlsxError> {
    configure_print_layout_plain(sheet)?;
    sheet.set_repeat_rows(repeat_first_row, repeat_last_row)?;
    Ok(())
}

pub(super) fn configure_print_layout_plain(sheet: &mut Worksheet) -> StdResult<(), XlsxError> {
    sheet
        .set_landscape()
        .set_paper_size(9)
        .set_print_fit_to_pages(1, 0)
        .set_print_center_horizontally(true)
        .set_margins(0.35, 0.35, 0.45, 0.45, 0.2, 0.2);
    Ok(())
}

/// 为指定文本列批量忽略 `NumberStoredAsText`（自动合并相邻列，避免重叠范围并拦截空数据区）。
pub(super) fn ignore_number_as_text_cols(
    sheet: &mut Worksheet,
    first_row: u32,
    last_row: u32,
    cols: &[u16],
) -> StdResult<(), XlsxError> {
    if last_row < first_row || cols.is_empty() {
        return Ok(());
    }
    let mut sorted = cols.to_vec();
    sorted.sort_unstable();
    sorted.dedup();

    let mut run_start = sorted[0];
    let mut run_end = sorted[0];
    for &col in &sorted[1..] {
        if col == run_end + 1 {
            run_end = col;
        } else {
            sheet.ignore_error_range(
                first_row,
                run_start,
                last_row,
                run_end,
                IgnoreError::NumberStoredAsText,
            )?;
            run_start = col;
            run_end = col;
        }
    }
    sheet.ignore_error_range(first_row, run_start, last_row, run_end, IgnoreError::NumberStoredAsText)?;
    Ok(())
}
