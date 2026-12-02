use std::result::Result as StdResult;

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Worksheet, XlsxError};

pub(super) const NAVY_DARK: &str = "1E3A5F";
pub(super) const HEADER_DEMAND_BG: &str = "243B53";
pub(super) const HEADER_DEMAND_BORDER: &str = "3E5C76";
pub(super) const HEADER_QUOTE_BG: &str = "B45309";
pub(super) const HEADER_QUOTE_BORDER: &str = "D97706";
pub(super) const SECTION_DEMAND_BG: &str = "E8EEF5";
pub(super) const SECTION_DEMAND_FG: &str = "1E3A5F";
pub(super) const SECTION_QUOTE_BG: &str = "FDE68A";
pub(super) const SECTION_QUOTE_FG: &str = "92400E";
pub(super) const BANNER_META_BG: &str = "F8FAFC";
pub(super) const BANNER_BORDER: &str = "CBD5E1";
pub(super) const ZEBRA_ALT_BG: &str = "F8FAFC";
pub(super) const DELIVERY_GROUP_ALT_BG: &str = "F3F6FA";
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
pub(super) const DELIVERY_TAB_COLOR: &str = "0F766E";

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

pub(super) fn quote_input_num_format(col: usize, quantity_scale: Option<u32>) -> &'static str {
    match col {
        10 => "#,##0.00##",
        11 => "General",
        12 => {
            if quantity_scale == Some(0) {
                "#,##0"
            } else {
                "General"
            }
        },
        13 => "#,##0.00",
        _ => "@",
    }
}

fn base_format() -> Format {
    Format::new().set_font_name("微软雅黑").set_align(FormatAlign::VerticalCenter).set_text_wrap()
}

pub(super) fn title_format() -> Format {
    base_format()
        .set_font_size(16)
        .set_bold()
        .set_font_color(TEXT_PRIMARY)
        .set_background_color("FFFFFF")
        .set_align(FormatAlign::Left)
        .set_indent(1)
        .set_border_top(FormatBorder::Medium)
        .set_border_top_color(NAVY_DARK)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_bottom_color(BORDER_LIGHT)
}

pub(super) fn meta_guide_format() -> Format {
    base_format()
        .set_font_size(9.5)
        .set_font_color(TEXT_MUTED)
        .set_background_color(BANNER_META_BG)
        .set_align(FormatAlign::Left)
        .set_indent(1)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_bottom_color(BANNER_BORDER)
}

pub(super) fn section_demand_format(left_outer: bool, right_boundary: bool) -> Format {
    base_format()
        .set_font_size(9.5)
        .set_bold()
        .set_font_color(SECTION_DEMAND_FG)
        .set_background_color(SECTION_DEMAND_BG)
        .set_align(FormatAlign::Center)
        .set_border_top(FormatBorder::Thin)
        .set_border_top_color(BANNER_BORDER)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_bottom_color(BANNER_BORDER)
        .set_border_left(FormatBorder::Thin)
        .set_border_left_color(if left_outer { BORDER_OUTER } else { BANNER_BORDER })
        .set_border_right(FormatBorder::Thin)
        .set_border_right_color(if right_boundary { HEADER_QUOTE_BORDER } else { BANNER_BORDER })
}

pub(super) fn section_quote_format() -> Format {
    base_format()
        .set_font_size(9.5)
        .set_bold()
        .set_font_color(SECTION_QUOTE_FG)
        .set_background_color(SECTION_QUOTE_BG)
        .set_align(FormatAlign::Center)
        .set_border(FormatBorder::Thin)
        .set_border_color(HEADER_QUOTE_BORDER)
}

pub(super) fn header_demand_format(is_first: bool, is_last_demand: bool) -> Format {
    base_format()
        .set_font_size(10.5)
        .set_bold()
        .set_font_color("FFFFFF")
        .set_background_color(HEADER_DEMAND_BG)
        .set_align(FormatAlign::Center)
        .set_border_top(FormatBorder::Thin)
        .set_border_top_color(HEADER_DEMAND_BORDER)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_bottom_color(HEADER_DEMAND_BORDER)
        .set_border_left(FormatBorder::Thin)
        .set_border_left_color(if is_first { BORDER_OUTER } else { HEADER_DEMAND_BORDER })
        .set_border_right(FormatBorder::Thin)
        .set_border_right_color(if is_last_demand { HEADER_QUOTE_BORDER } else { HEADER_DEMAND_BORDER })
}

pub(super) fn header_quote_format() -> Format {
    base_format()
        .set_font_size(10.5)
        .set_bold()
        .set_font_color("FFFFFF")
        .set_background_color(HEADER_QUOTE_BG)
        .set_align(FormatAlign::Center)
        .set_border(FormatBorder::Thin)
        .set_border_color(HEADER_QUOTE_BORDER)
}

pub(super) fn quote_data_format(
    col: usize,
    is_alt: bool,
    is_last_row: bool,
    num_format: Option<&str>,
) -> Format {
    let mut format = base_format();
    let is_editable = (10..=14).contains(&col);

    if is_editable {
        let bg = if is_alt { INPUT_BG_ODD } else { INPUT_BG_EVEN };
        format = format
            .set_font_size(10.5)
            .set_font_color(TEXT_PRIMARY)
            .set_background_color(bg)
            .set_indent(1)
            .set_align(if col == 14 { FormatAlign::Left } else { FormatAlign::Right })
            .set_border_top(FormatBorder::Thin)
            .set_border_top_color(INPUT_BORDER)
            .set_border_left(FormatBorder::Thin)
            .set_border_left_color(if col == 10 { HEADER_QUOTE_BORDER } else { INPUT_BORDER })
            .set_border_right(FormatBorder::Thin)
            .set_border_right_color(if col == 14 { HEADER_QUOTE_BORDER } else { INPUT_BORDER });
        if is_last_row {
            format = format.set_border_bottom(FormatBorder::Medium).set_border_bottom_color(HEADER_QUOTE_BG);
        } else {
            format = format.set_border_bottom(FormatBorder::Thin).set_border_bottom_color(INPUT_BORDER);
        }
    } else {
        let bg = if is_alt { ZEBRA_ALT_BG } else { "FFFFFF" };
        format = format
            .set_background_color(bg)
            .set_border_top(FormatBorder::Hair)
            .set_border_top_color(BORDER_LIGHT)
            .set_border_left(if col == 0 { FormatBorder::Thin } else { FormatBorder::Hair })
            .set_border_left_color(if col == 0 { BORDER_OUTER } else { BORDER_LIGHT })
            .set_border_right(if col == 9 { FormatBorder::Thin } else { FormatBorder::Hair })
            .set_border_right_color(if col == 9 { HEADER_QUOTE_BORDER } else { BORDER_LIGHT });
        if is_last_row {
            format = format.set_border_bottom(FormatBorder::Medium).set_border_bottom_color(HEADER_DEMAND_BG);
        } else {
            format = format.set_border_bottom(FormatBorder::Thin).set_border_bottom_color(BORDER_LIGHT);
        }

        format = match col {
            0 => format.set_font_size(10).set_font_color(TEXT_MUTED).set_align(FormatAlign::Center),
            1 => format
                .set_font_size(10.5)
                .set_bold()
                .set_font_color(TEXT_PRIMARY)
                .set_align(FormatAlign::Left)
                .set_indent(1),
            5 | 7 => format.set_font_size(10).set_font_color(TEXT_BODY).set_align(FormatAlign::Center),
            6 => format
                .set_font_size(10.5)
                .set_bold()
                .set_font_color(TEXT_PRIMARY)
                .set_align(FormatAlign::Right)
                .set_indent(1),
            9 => format
                .set_font_size(9.5)
                .set_font_color(TEXT_LINK_HINT)
                .set_align(FormatAlign::Left)
                .set_indent(1),
            _ => {
                format.set_font_size(10).set_font_color(TEXT_BODY).set_align(FormatAlign::Left).set_indent(1)
            },
        };
    }

    if let Some(pattern) = num_format {
        format = format.set_num_format(pattern);
    } else {
        format = format.set_num_format("@");
    }
    format
}

pub(super) fn delivery_data_format(
    col: usize,
    is_alt_group: bool,
    is_group_start: bool,
    is_last_row: bool,
    num_format: Option<&str>,
) -> Format {
    let bg = if is_alt_group { DELIVERY_GROUP_ALT_BG } else { "FFFFFF" };
    let mut format = base_format()
        .set_font_size(10)
        .set_background_color(bg)
        .set_border_top(if is_group_start { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_top_color(if is_group_start { BORDER_GROUP } else { BORDER_LIGHT })
        .set_border_bottom(if is_last_row { FormatBorder::Medium } else { FormatBorder::Hair })
        .set_border_bottom_color(if is_last_row { HEADER_DEMAND_BG } else { BORDER_LIGHT })
        .set_border_left(if col == 0 { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_left_color(if col == 0 { BORDER_OUTER } else { BORDER_LIGHT })
        .set_border_right(if col == 9 { FormatBorder::Thin } else { FormatBorder::Hair })
        .set_border_right_color(if col == 9 { BORDER_OUTER } else { BORDER_LIGHT });

    format = match col {
        0 => format.set_bold().set_font_color(NAVY_DARK).set_align(FormatAlign::Center),
        2 => format.set_bold().set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Left).set_indent(1),
        3 | 9 => format.set_font_color(TEXT_MUTED).set_align(FormatAlign::Left).set_indent(1),
        4 => format.set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Left).set_indent(1),
        5 => format.set_font_color(TEXT_BODY).set_align(FormatAlign::Right).set_indent(1),
        6 => format.set_bold().set_font_color(TEXT_PRIMARY).set_align(FormatAlign::Right).set_indent(1),
        7 | 8 => format.set_font_color(TEXT_BODY).set_align(FormatAlign::Center),
        _ => format.set_font_color(TEXT_BODY).set_align(FormatAlign::Left).set_indent(1),
    };

    if let Some(pattern) = num_format {
        format = format.set_num_format(pattern);
    } else {
        format = format.set_num_format("@");
    }
    format
}

pub(super) fn delivery_empty_format() -> Format {
    base_format()
        .set_font_size(10)
        .set_font_color(TEXT_MUTED)
        .set_background_color(BANNER_META_BG)
        .set_align(FormatAlign::Center)
        .set_border_top(FormatBorder::Thin)
        .set_border_top_color(BORDER_LIGHT)
        .set_border_left(FormatBorder::Thin)
        .set_border_left_color(BORDER_LIGHT)
        .set_border_right(FormatBorder::Thin)
        .set_border_right_color(BORDER_LIGHT)
        .set_border_bottom(FormatBorder::Medium)
        .set_border_bottom_color(HEADER_DEMAND_BG)
}

pub(super) fn configure_print_layout(
    sheet: &mut Worksheet,
    repeat_first_row: u32,
    repeat_last_row: u32,
) -> StdResult<(), XlsxError> {
    sheet
        .set_landscape()
        .set_paper_size(9)
        .set_print_fit_to_pages(1, 0)
        .set_print_center_horizontally(true)
        .set_margins(0.35, 0.35, 0.45, 0.45, 0.2, 0.2)
        .set_repeat_rows(repeat_first_row, repeat_last_row)?;
    Ok(())
}
