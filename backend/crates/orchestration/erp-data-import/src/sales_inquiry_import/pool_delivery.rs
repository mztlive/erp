//! 重算系统配送联动公式；不执行任意公式，也不信任文件中的公式缓存。

use std::collections::BTreeMap;
use std::sync::LazyLock;

use erp_sales::entity::sales_inquiry_import::InquiryImportIssue;
use erp_sales::entity::sales_inquiry_pool::{
    POOL_SHEET, POOL_TABLE_NAME, PoolTemplateVersion, automatic_delivery_formula,
};
use regex::{Regex, escape};

use super::parse::{Cell, DELIVERY_SHEET, Row, data_rows_from, issue};
use crate::{Error, Result};

static LINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r#"MATCH\("(line-[1-9][0-9]*)",{}\[配送关联\],0\)"#, escape(POOL_TABLE_NAME)))
        .expect("static link regex")
});

struct SourceProduct {
    name: String,
    sku: String,
    spu: String,
    quantity: String,
}

// 按选品中的稳定关联重算白名单自动列，再映射为已有配送校验输入。
//
// `products` 保留完整选品页，`rows` 为配送原始行，`version` 为模板版本，`errors` 收集逐行错误。
//
// 返回不含名称、SPU 等展示字段的配送行（固定 10 列），保留原始行号。
//
// 必要选品列缺失或关联重复时拒绝；任意其他公式交给统一公式校验拒绝。
pub(super) fn delivery_rows(
    products: &[Row],
    mut rows: Vec<Row>,
    version: PoolTemplateVersion,
    errors: &mut Vec<InquiryImportIssue>,
) -> Result<Vec<Row>> {
    let sources = source_products(products, version)?;
    let header_row = version.delivery_header_row();
    let headers = version.delivery_headers();
    for row in rows.iter_mut().filter(|row| row.number > header_row) {
        resolve_row(row, &sources, version, headers, errors);
    }

    Ok(data_rows_from(rows, DELIVERY_SHEET, headers, header_row, errors)
        .into_iter()
        .map(|row| Row {
            number: row.number,
            cells: row
                .cells
                .into_iter()
                .enumerate()
                .filter_map(|(index, cell)| match version {
                    PoolTemplateVersion::V5 => matches!(index, 1..=10).then_some(cell),
                    _ => matches!(index, 1 | 3..=11).then_some(cell),
                })
                .collect(),
        })
        .collect())
}

fn source_products(rows: &[Row], version: PoolTemplateVersion) -> Result<BTreeMap<String, SourceProduct>> {
    let source_fields = version.delivery_source_headers();
    let is_v5 = version == PoolTemplateVersion::V5;
    let header = rows.iter().find(|row| row.number == 2).ok_or_else(|| missing_source(version))?;
    let columns = source_fields
        .iter()
        .map(|name| {
            header.cells.iter().position(|cell| cell.value == *name).ok_or_else(|| missing_source(version))
        })
        .collect::<Result<Vec<_>>>()?;

    let mut sources = BTreeMap::new();
    for row in rows.iter().filter(|row| row.number > 2) {
        if row.cells.iter().all(|cell| cell.value.is_empty() && !cell.formula) {
            continue;
        }
        let values = columns
            .iter()
            .map(|index| row.cells.get(*index).map_or("", |cell| cell.value.as_str()))
            .collect::<Vec<_>>();
        let product = SourceProduct {
            name: values[1].to_owned(),
            sku: values[2].to_owned(),
            spu: if is_v5 { String::new() } else { values[3].to_owned() },
            quantity: values[if is_v5 { 3 } else { 4 }].to_owned(),
        };
        if values[0].is_empty() || sources.insert(values[0].to_owned(), product).is_some() {
            return Err(Error::ValidationError(crate::errors::formatting::sales_inquiry_import!(
                values_sources_insert_invalid,
                row.number,
                POOL_SHEET = POOL_SHEET
            )));
        }
    }
    Ok(sources)
}

fn missing_source(version: PoolTemplateVersion) -> Error {
    match version {
        PoolTemplateVersion::V5 => {
            crate::errors::messages::sales_inquiry_import::selection_delivery_source_invalid()
        },
        _ => crate::errors::messages::sales_inquiry_import::spu_sku_invalid(),
    }
}

fn auto_fields(version: PoolTemplateVersion) -> &'static [(usize, &'static str)] {
    match version {
        PoolTemplateVersion::V5 => &[(0, "商品名称"), (1, "SKU 编号"), (8, "需求数量")],
        _ => &[(0, "商品名称"), (1, "SKU 编号"), (2, "SPU 编号"), (9, "需求数量")],
    }
}

fn resolve_row(
    row: &mut Row,
    sources: &BTreeMap<String, SourceProduct>,
    version: PoolTemplateVersion,
    headers: &[&str],
    errors: &mut Vec<InquiryImportIssue>,
) {
    let is_v5 = version == PoolTemplateVersion::V5;
    let mut keys = Vec::new();
    for &(column, field) in auto_fields(version) {
        let Some(cell) = row.cells.get_mut(column).filter(|cell| cell.formula) else { continue };
        let Some(key) = formula_key(cell, field) else { continue };
        let Some(source) = sources.get(&key) else {
            issue(
                errors,
                DELIVERY_SHEET,
                row.number,
                headers[column],
                "关联商品已从选品页移除，请核对该行配送资料",
            );
            continue;
        };

        let value = if source.quantity.is_empty() {
            ""
        } else {
            match column {
                0 => &source.name,
                1 => &source.sku,
                2 if !is_v5 => &source.spu,
                _ => &source.quantity,
            }
        };
        *cell = Cell { value: value.into(), text: true, ..Default::default() };
        keys.push(key);
    }

    if let Some(key) = keys.first() {
        let source = &sources[key];
        let sku = row.cells.get(1).map_or("", |cell| cell.value.as_str());
        if keys.iter().any(|other| other != key) || (!sku.is_empty() && sku != source.sku) {
            issue(
                errors,
                DELIVERY_SHEET,
                row.number,
                "SKU 编号",
                "自动商品信息与该行 SKU 不一致，请核对配送行，避免地址错配",
            );
        }
    }
}

fn formula_key(cell: &Cell, field: &str) -> Option<String> {
    let formula = cell.formula_text.as_deref()?;
    let key = LINK_RE.captures(formula)?.get(1)?.as_str();
    (formula == automatic_delivery_formula(key, field)).then(|| key.into())
}

#[cfg(test)]
mod tests {
    use erp_sales::entity::sales_inquiry_pool::{
        POOL_DELIVERY_HEADERS as HEADERS, POOL_DELIVERY_HEADERS_V5 as HEADERS_V5,
        POOL_DELIVERY_SOURCE_HEADERS as SOURCE_FIELDS,
        POOL_DELIVERY_SOURCE_HEADERS_V5 as SOURCE_FIELDS_V5,
    };

    use super::*;

    fn text(value: &str) -> Cell {
        Cell { value: value.into(), text: true, ..Default::default() }
    }

    fn source(key: &str, sku: &str, quantity: &str, number: u32) -> Row {
        Row { number, cells: [key, "商品名称", sku, "000-SPU", quantity].map(text).to_vec() }
    }

    fn sources(quantity: &str) -> Vec<Row> {
        vec![
            Row { number: 2, cells: SOURCE_FIELDS.map(text).to_vec() },
            source("line-1", "00123", quantity, 3),
        ]
    }

    fn automatic_row(number: u32) -> Row {
        let mut row = Row { number, cells: vec![Cell::default(); 12] };
        for (index, field) in [(0, "商品名称"), (1, "SKU 编号"), (2, "SPU 编号"), (9, "需求数量")]
        {
            row.cells[index] = Cell {
                value: "incorrect-cache".into(),
                formula: true,
                formula_text: Some(automatic_delivery_formula("line-1", field)),
                ..Default::default()
            };
        }
        row
    }

    fn parse_row(products: &[Row], row: Row, errors: &mut Vec<InquiryImportIssue>) -> Vec<Row> {
        delivery_rows(
            products,
            vec![Row { number: 1, cells: HEADERS.map(text).to_vec() }, row],
            PoolTemplateVersion::V2,
            errors,
        )
        .unwrap()
    }

    #[test]
    fn automatic_columns_recompute_from_selection_and_ignore_cached_values() {
        let mut errors = vec![];
        let rows = parse_row(&sources("2.5"), automatic_row(8), &mut errors);
        assert!(errors.is_empty());
        assert_eq!(rows[0].number, 8);
        assert_eq!(rows[0].cells[0].value, "00123");
        assert!(rows[0].cells[0].text);
        assert_eq!(rows[0].cells[7].value, "2.5");
        assert!(!rows[0].cells.iter().any(|cell| cell.formula));
    }

    #[test]
    fn deselection_clears_automatic_values_but_preserves_entered_address_for_validation() {
        let mut errors = vec![];
        assert!(parse_row(&sources(""), automatic_row(8), &mut errors).is_empty());

        let mut row = automatic_row(8);
        row.cells[3] = text("收件人");
        row.cells[4] = text("0012345");
        let rows = parse_row(&sources(""), row, &mut errors);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].cells[0].value.is_empty());
        assert_eq!(rows[0].cells[1].value, "收件人");
        assert_eq!(rows[0].cells[2].value, "0012345");
    }

    #[test]
    fn selection_sorting_keeps_sku_and_address_binding_and_manual_split_quantity() {
        let mut products = sources("6");
        products[1].number = 4;
        products.insert(1, source("line-2", "002", "9", 3));
        let mut row = automatic_row(12);
        row.cells[3] = text("固定收件人");
        row.cells[9] = text("2");
        let mut errors = vec![];
        let rows = parse_row(&products, row, &mut errors);
        assert!(errors.is_empty());
        assert_eq!(rows[0].cells[0].value, "00123");
        assert_eq!(rows[0].cells[1].value, "固定收件人");
        assert_eq!(rows[0].cells[7].value, "2");
    }

    #[test]
    fn changed_formulas_mixed_keys_and_deleted_sources_are_rejected() {
        let mut row = automatic_row(8);
        row.cells[9].formula_text = Some("1+1".into());
        let mut errors = vec![];
        parse_row(&sources("2"), row, &mut errors);
        assert!(errors.iter().any(|error| error.column == "配送数量"));

        let mut row = automatic_row(8);
        row.cells[1] = text("other-sku");
        let mut errors = vec![];
        parse_row(&sources("2"), row, &mut errors);
        assert!(errors.iter().any(|error| error.message.contains("地址错配")));

        let mut errors = vec![];
        parse_row(&sources("2")[..1], automatic_row(8), &mut errors);
        assert!(errors.iter().any(|error| error.message.contains("已从选品页移除")));
    }

    #[test]
    fn duplicate_source_links_and_missing_identity_columns_are_rejected() {
        let mut products = sources("2");
        products.push(source("line-1", "002", "3", 4));
        assert!(delivery_rows(&products, vec![], PoolTemplateVersion::V2, &mut vec![]).is_err());
        assert!(delivery_rows(&[], vec![], PoolTemplateVersion::V2, &mut vec![]).is_err());
    }

    #[test]
    fn delivery_projection_keeps_column_order_and_formula_metadata() {
        let mut row = Row {
            number: 8,
            cells: [
                "商品名称",
                "00123",
                "000-SPU",
                "张三",
                "0013800000000",
                "上海市",
                "上海市",
                "浦东新区",
                "测试路",
                "2",
                "2026-11-01",
                "送到门",
            ]
            .map(text)
            .to_vec(),
        };
        row.cells[9] = Cell {
            value: "2".into(),
            numeric: true,
            formula: true,
            formula_text: Some("1+1".into()),
            ..Default::default()
        };
        let mut errors = Vec::new();
        let rows = parse_row(&sources("2"), row, &mut errors);
        assert_eq!(rows[0].number, 8);
        assert_eq!(
            rows[0].cells.iter().map(|cell| cell.value.as_str()).collect::<Vec<_>>(),
            [
                "00123",
                "张三",
                "0013800000000",
                "上海市",
                "上海市",
                "浦东新区",
                "测试路",
                "2",
                "2026-11-01",
                "送到门",
            ]
        );
        assert!(rows[0].cells[2].text);
        let quantity = &rows[0].cells[7];
        assert!(!quantity.text && quantity.numeric && quantity.formula);
        assert_eq!(quantity.formula_text.as_deref(), Some("1+1"));

        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].column, "配送数量");
    }

    #[test]
    fn v5_delivery_resolves_without_spu_and_supports_banner_and_split_quantities() {
        let products = vec![
            Row { number: 2, cells: SOURCE_FIELDS_V5.map(text).to_vec() },
            Row { number: 3, cells: ["line-1", "礼盒", "00123", "100"].map(text).to_vec() },
        ];
        let mut row_a = Row { number: 3, cells: vec![Cell::default(); 11] };
        let mut row_b = Row { number: 4, cells: vec![Cell::default(); 11] };
        for (index, field) in [(0, "商品名称"), (1, "SKU 编号"), (8, "需求数量")] {
            let formula = automatic_delivery_formula("line-1", field);
            row_a.cells[index] = Cell {
                value: "stale".into(),
                formula: true,
                formula_text: Some(formula.clone()),
                ..Default::default()
            };
            row_b.cells[index] = Cell {
                value: "stale".into(),
                formula: true,
                formula_text: Some(formula),
                ..Default::default()
            };
        }
        row_a.cells[2] = text("张三");
        row_a.cells[8] = text("60");
        row_b.cells[2] = text("李四");
        row_b.cells[8] = text("40");

        let mut errors = Vec::new();
        let rows = delivery_rows(
            &products,
            vec![
                Row { number: 1, cells: vec![text("① 自动带出")] },
                Row { number: 2, cells: HEADERS_V5.map(text).to_vec() },
                row_a,
                row_b,
            ],
            PoolTemplateVersion::V5,
            &mut errors,
        )
        .unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cells.len(), 10);
        assert_eq!(rows[0].cells[0].value, "00123");
        assert_eq!(rows[0].cells[1].value, "张三");
        assert_eq!(rows[0].cells[7].value, "60");
        assert_eq!(rows[1].cells[1].value, "李四");
        assert_eq!(rows[1].cells[7].value, "40");

        // 篡改第 9 列（索引 8）公式以及第 1 行分组条含公式都会被拦截。
        let mut bad_row = Row { number: 3, cells: vec![Cell::default(); 11] };
        bad_row.cells[0] = text("礼盒");
        bad_row.cells[1] = text("00123");
        bad_row.cells[8] = Cell {
            value: "10".into(),
            formula: true,
            formula_text: Some("5+5".into()),
            ..Default::default()
        };
        let mut bad_errors = Vec::new();
        delivery_rows(
            &products,
            vec![
                Row {
                    number: 1,
                    cells: vec![Cell {
                        value: "1".into(),
                        formula: true,
                        formula_text: Some("1".into()),
                        ..Default::default()
                    }],
                },
                Row { number: 2, cells: HEADERS_V5.map(text).to_vec() },
                bad_row,
            ],
            PoolTemplateVersion::V5,
            &mut bad_errors,
        )
        .unwrap();
        assert!(bad_errors.iter().any(|e| e.row_number == 1 && e.column == "表头"));
        assert!(bad_errors.iter().any(|e| e.row_number == 3 && e.column == "配送数量"));
    }
}
