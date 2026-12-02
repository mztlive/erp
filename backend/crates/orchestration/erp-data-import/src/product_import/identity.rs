//! 导入编号与金额规范化。

use std::collections::HashMap;

use erp_catalog::entity::catalog::product_import::{
    IMPORT_NAME_MAX_CHARS, IMPORT_SPEC_MAX_CHARS, collapse_import_text, first_import_barcode,
    import_brand_name, is_import_blank, truncate_import_text,
};
use erp_catalog::entity::catalog::{Sku, SkuRevision};
use erp_catalog::{PRODUCT_IMPORT_HEADERS, PRODUCT_IMPORT_NAME_COLUMN, SpecEntryInput};
use erp_core::money::{Amount, Quantity};
use rust_decimal::Decimal;
use sha2::{Digest, Sha256};

use super::add_sku::sku_signature;
use super::legacy;
use crate::{Error, Result};

/// SKU 规格维度名：同一产品编码下用规格值区分 SKU。
pub const SKU_SPEC_NAME: &str = "规格";
/// 规格值最大字符数，与规格签名分量上限一致。
const SKU_SPEC_VALUE_MAX_CHARS: usize = 64;

/// 一行导入所需的已规范化字段。
#[derive(Debug, Clone)]
pub struct NormalizedImportRow {
    /// Excel 行号。
    pub row_number: u32,
    /// 商品编号。
    pub product_no: String,
    /// SKU 编号。
    pub sku_no: String,
    /// 商品/SKU 名称。
    pub name: String,
    /// 规格。
    pub specification: Option<String>,
    /// 品牌名称。
    pub brand_name: String,
    /// 分类名称。
    pub category_name: String,
    /// 条码。
    pub barcode: Option<String>,
    /// 公司一件代发含税参考价。
    pub sales_price: Option<Amount>,
    /// 公司集采含税参考价。
    pub bulk_price: Option<Amount>,
    /// 公司集采参考价起订量；空值不启用集采自动取价。
    pub bulk_min_quantity: Option<Quantity>,
    /// 市场价。
    pub market_price: Option<Amount>,
    /// 是否来自模板「产品编码」列（相同编码归入同一 SPU）。
    pub coded_spu: bool,
    /// SKU 规格；有产品编码时用于区分同一 SPU 下的多个 SKU。
    pub spec_entries: Vec<SpecEntryInput>,
}

impl NormalizedImportRow {
    // 规格和条码同时定位到不同 SKU 时拒绝，防止将供给关联到错误规格。
    pub(super) fn matching_sku<'a>(
        &self,
        skus: &'a [Sku],
        revisions: &HashMap<String, SkuRevision>,
    ) -> Result<Option<&'a Sku>> {
        let signature = sku_signature(self)?;
        let by_spec = skus.iter().find(|sku| sku.specification_signature == signature);
        let by_barcode = self.barcode.as_ref().and_then(|barcode| {
            skus.iter().find(|sku| {
                revisions.get(&sku.base.id).is_some_and(|revision| revision.barcode.as_ref() == Some(barcode))
            })
        });
        if let (Some(left), Some(right)) = (by_spec, by_barcode)
            && left.base.id != right.base.id
        {
            return Err(Error::ValidationError(
                crate::errors::messages::product_import::SKU_SPECIFICATION_INVALID.into(),
            ));
        }
        Ok(by_spec.or(by_barcode))
    }
}

/// 把模板单元格映射为建品输入。
///
/// `cells`：已由模板解析校验的单元格。
///
/// 返回规范化后的导入行。
///
/// 名称为空、分类为空或价格无法解析时返回校验错误。
pub fn normalize_import_row(row_number: u32, cells: &[String]) -> Result<NormalizedImportRow> {
    let cell = |index: usize| cells.get(index).map(String::as_str).unwrap_or("");
    let name_raw = collapse_import_text(cell(PRODUCT_IMPORT_NAME_COLUMN - 1));
    if is_import_blank(&name_raw) {
        return Err(Error::ValidationError(crate::errors::messages::product_import::NAME_REQUIRED.into()));
    }
    let category_name = collapse_import_text(cell(6));
    if is_import_blank(&category_name) {
        return Err(Error::ValidationError(
            crate::errors::messages::product_import::IS_IMPORT_BLANK_CATEGORY_NAME_INVALID.into(),
        ));
    }

    let spec_raw = cell(8);
    let specification = if is_import_blank(spec_raw) {
        None
    } else {
        Some(truncate_import_text(&collapse_import_text(spec_raw), IMPORT_SPEC_MAX_CHARS))
    };
    let barcode = first_import_barcode(cell(1));
    let name = truncate_import_text(&name_raw, IMPORT_NAME_MAX_CHARS);
    let coded = explicit_product_code(cell(0));
    let coded_spu = coded.is_some();
    let product_no = coded.unwrap_or_else(|| {
        stable_code("PRD", &[&name, specification.as_deref().unwrap_or(""), barcode.as_deref().unwrap_or("")])
    });
    let spec_entries = import_spec_entries(coded_spu, specification.as_deref(), barcode.as_deref(), &name);

    let price_column: Option<usize> = match cells.len() {
        legacy::SUPPLY_COLUMNS => None,
        len if len == PRODUCT_IMPORT_HEADERS.len() => Some(16),
        _ => Some(9),
    };
    let price = |offset: usize| price_column.map_or("", |index| cell(index + offset));
    Ok(NormalizedImportRow {
        row_number,
        sku_no: format!("{product_no}-01"),
        product_no,
        name,
        specification,
        brand_name: import_brand_name(cell(5)),
        category_name,
        barcode,
        sales_price: parse_optional_amount(price(0), PRODUCT_IMPORT_HEADERS[16])?,
        bulk_price: parse_optional_amount(price(1), PRODUCT_IMPORT_HEADERS[17])?,
        bulk_min_quantity: parse_optional_quantity(price(2), PRODUCT_IMPORT_HEADERS[18])?,
        market_price: parse_optional_amount(cell(12), PRODUCT_IMPORT_HEADERS[12])?,
        coded_spu,
        spec_entries,
    })
}

// 有产品编码时冻结用于同一 SPU 区分 SKU 的规格维度。
fn import_spec_entries(
    coded_spu: bool,
    specification: Option<&str>,
    barcode: Option<&str>,
    name: &str,
) -> Vec<SpecEntryInput> {
    if !coded_spu {
        return Vec::new();
    }
    vec![SpecEntryInput {
        attribute_code: SKU_SPEC_NAME.to_string(),
        attribute_value_code: sku_spec_value(specification, barcode, name),
    }]
}

/// 读取模板「产品编码」；空白或占位视为未提供。
///
/// `raw`：产品编码单元格。
///
/// 有编码时返回规范化编号。
pub fn explicit_product_code(raw: &str) -> Option<String> {
    let trimmed = collapse_import_text(raw);
    if is_import_blank(&trimmed) { None } else { Some(truncate_import_text(&trimmed.replace(' ', "-"), 64)) }
}

/// 同一产品编码下用于区分 SKU 的规格值。
///
/// `spec`：产品规格；`barcode`：条码；`name`：商品名称。
///
/// 优先规格，其次条码，最后名称。
pub fn sku_spec_value(spec: Option<&str>, barcode: Option<&str>, name: &str) -> String {
    if let Some(spec) = spec.filter(|value| !is_import_blank(value)) {
        return truncate_import_text(spec, SKU_SPEC_VALUE_MAX_CHARS);
    }
    if let Some(barcode) = barcode.filter(|value| !is_import_blank(value)) {
        return truncate_import_text(barcode, SKU_SPEC_VALUE_MAX_CHARS);
    }
    truncate_import_text(name, SKU_SPEC_VALUE_MAX_CHARS)
}

/// 生成稳定导入代码。
///
/// `prefix`：代码前缀；`parts`：参与哈希的文本。
///
/// 返回 `PREFIX-` 加 12 位十六进制摘要。
pub fn stable_code(prefix: &str, parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0u8]);
    }
    let digest = hasher.finalize();
    format!("{prefix}-{}", hex::encode(&digest[..6])).to_uppercase()
}

// 解析可空公司参考价；供应商成本列不进入本入口。
fn parse_optional_amount(value: &str, column: &str) -> Result<Option<Amount>> {
    if is_import_blank(value) {
        return Ok(None);
    }
    let text = collapse_import_text(value);
    text.parse::<Amount>().map(Some).map_err(|_| {
        Error::ValidationError(crate::errors::formatting::product_import!(
            parse_optional_amount_amount_invalid,
            column = column
        ))
    })
}

// 解析可空集采起订量；显式零值或负值必须拒绝，不能降级成未维护。
fn parse_optional_quantity(value: &str, column: &str) -> Result<Option<Quantity>> {
    if is_import_blank(value) {
        return Ok(None);
    }
    let quantity = collapse_import_text(value).parse::<Quantity>().map_err(|_| {
        Error::ValidationError(crate::errors::formatting::product_import!(
            parse_optional_quantity_quantity_invalid,
            column = column
        ))
    })?;
    if quantity.to_decimal() <= Decimal::ZERO {
        return Err(Error::ValidationError(crate::errors::formatting::product_import!(
            quantity_to_decimal_invalid,
            column = column
        )));
    }
    Ok(Some(quantity))
}

#[cfg(test)]
mod tests {
    use erp_catalog::PRODUCT_IMPORT_HEADERS as JOINT_HEADERS;

    use super::{normalize_import_row, stable_code};
    use crate::Error;
    use crate::product_import::legacy::COMPACT_HEADERS as PRODUCT_IMPORT_HEADERS;

    // 验证：公司售价读取新列，供应商条款不得代填；可空字段保留未维护状态。
    #[test]
    fn joint_template_prices_are_optional_and_independent() {
        let mut cells = vec![String::new(); JOINT_HEADERS.len()];
        cells[6] = "小家电".into();
        cells[7] = "九阳绞肉机".into();
        cells[9] = "70.1234".into();
        cells[10] = "60.00".into();
        cells[11] = "12".into();

        for blank in ["", "-", "无"] {
            for cell in &mut cells[16..19] {
                *cell = blank.into();
            }
            let row = normalize_import_row(2, &cells).unwrap();
            assert!(row.sales_price.is_none());
            assert!(row.bulk_price.is_none());
            assert!(row.bulk_min_quantity.is_none());
        }

        cells[16] = "92".into();
        cells[17] = "84".into();
        cells[18] = "30.5".into();
        let row = normalize_import_row(2, &cells).unwrap();
        assert_eq!(row.sales_price.unwrap().to_string(), "92");
        assert_eq!(row.bulk_price.unwrap().to_string(), "84");
        assert_eq!(row.bulk_min_quantity.unwrap().to_string(), "30.5");

        for (index, value) in [(16, "bad"), (17, "1.001"), (18, "0"), (18, "-1"), (18, "1.0000001")] {
            let mut invalid = cells.clone();
            invalid[index] = value.into();
            assert!(matches!(normalize_import_row(2, &invalid), Err(Error::ValidationError(message))
                if message.contains(JOINT_HEADERS[index])));
        }
    }

    #[test]
    fn stable_code_is_deterministic() {
        assert_eq!(stable_code("BRD", &["莲香楼"]), stable_code("BRD", &["莲香楼"]));
        assert_ne!(stable_code("BRD", &["莲香楼"]), stable_code("BRD", &["法丽兹"]));
    }

    #[test]
    fn name_and_category_are_required() {
        let mut cells = vec![String::new(); PRODUCT_IMPORT_HEADERS.len()];
        assert!(normalize_import_row(2, &cells).is_err());
        cells[7] = "莲香楼凤梨酥".into();
        assert!(normalize_import_row(2, &cells).is_err());
        cells[6] = "酥点".into();
        let row = normalize_import_row(2, &cells).unwrap();
        assert_eq!(row.category_name, "酥点");
        assert!(row.product_no.starts_with("PRD-"));
        assert!(!row.coded_spu);
        assert!(row.spec_entries.is_empty());
    }

    #[test]
    fn same_product_code_shares_spu_and_splits_skus() {
        let mut first = vec![String::new(); PRODUCT_IMPORT_HEADERS.len()];
        first[0] = "FSY-1".into();
        first[6] = "米".into();
        first[7] = "东北大米".into();
        first[8] = "5kg".into();
        let mut second = first.clone();
        second[8] = "10kg".into();
        let left = normalize_import_row(2, &first).unwrap();
        let right = normalize_import_row(3, &second).unwrap();
        assert_eq!(left.product_no, "FSY-1");
        assert_eq!(right.product_no, "FSY-1");
        assert_eq!(left.spec_entries[0].attribute_value_code, "5kg");
        assert_eq!(right.spec_entries[0].attribute_value_code, "10kg");
    }

    // 验证：精简模板分别读取公司代发价、集采价、起订量与市场价。
    #[test]
    fn compact_template_prices_and_minimum_are_independent() {
        let mut cells = vec![String::new(); PRODUCT_IMPORT_HEADERS.len()];
        cells[6] = "米".into();
        cells[7] = "东北大米".into();
        cells[9] = "40.00".into();
        cells[10] = "38.00".into();
        cells[11] = "12.5".into();
        cells[12] = "50.00".into();
        let row = normalize_import_row(2, &cells).unwrap();
        assert_eq!(row.sales_price.unwrap().to_string(), "40.00");
        assert_eq!(row.bulk_price.unwrap().to_string(), "38.00");
        assert_eq!(row.bulk_min_quantity.unwrap().to_string(), "12.5");
        assert_eq!(row.market_price.unwrap().to_string(), "50.00");

        cells[10].clear();
        cells[11].clear();
        let unmaintained = normalize_import_row(2, &cells).unwrap();
        assert!(unmaintained.bulk_price.is_none());
        assert!(unmaintained.bulk_min_quantity.is_none());
    }

    // 验证：起订量保留未维护与非法值的差异；任意非正数不得启用集采参考价。
    #[test]
    fn bulk_minimum_rejects_invalid_and_non_positive_quantities() {
        let mut cells = vec![String::new(); PRODUCT_IMPORT_HEADERS.len()];
        cells[6] = "米".into();
        cells[7] = "东北大米".into();
        for value in ["0", "-1", "NaN", "invalid", "1.0000001"] {
            cells[11] = value.into();
            assert!(normalize_import_row(2, &cells).is_err(), "invalid quantity: {value}");
        }
    }
}
