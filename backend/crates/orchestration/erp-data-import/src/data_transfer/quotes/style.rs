use rust_xlsxwriter::{Format, FormatAlign, FormatBorder};

pub(super) use super::super::excel_style::{
    BANNER_BORDER, BANNER_META_BG, BORDER_GROUP, BORDER_LIGHT, BORDER_OUTER,
    GROUP_ALT_BG as DELIVERY_GROUP_ALT_BG, HEADER_AMBER_BG as HEADER_QUOTE_BG,
    HEADER_AMBER_BORDER as HEADER_QUOTE_BORDER, HEADER_SLATE_BG as HEADER_DEMAND_BG,
    HEADER_SLATE_BORDER as HEADER_DEMAND_BORDER, INPUT_BG_EVEN, INPUT_BG_ODD, INPUT_BORDER, NAVY_DARK,
    SECTION_AMBER_BG as SECTION_QUOTE_BG, SECTION_AMBER_FG as SECTION_QUOTE_FG,
    SECTION_SLATE_BG as SECTION_DEMAND_BG, SECTION_SLATE_FG as SECTION_DEMAND_FG,
    TAB_SECONDARY as DELIVERY_TAB_COLOR, TEXT_BODY, TEXT_LINK_HINT, TEXT_MUTED, TEXT_PRIMARY, ZEBRA_ALT_BG,
    adaptive_width, base_format, configure_print_layout, exact_excel_number, header_amber_format,
    quantity_num_format, row_height_px,
};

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
    header_amber_format()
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
