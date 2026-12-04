use rust_decimal::Decimal;

// 生成读模型通用查询导出内容时，编码报表 CSV 行，危险文本加单引号，合法十进制数值保留原文。
//
// 调用参数：
// * `values` - 按报表列顺序排列的原始单元格。
//
// 返回各单元格加双引号、内部引号转义后以逗号连接的行。
pub(crate) fn csv_record(values: &[&str]) -> String {
    values.iter().map(|value| csv_cell(value)).collect::<Vec<_>>().join(",")
}

fn csv_cell(value: &str) -> String {
    let trimmed = value.trim_start();
    let numeric = value.parse::<Decimal>().is_ok();
    let dangerous =
        !numeric && (trimmed.starts_with(['=', '+', '-', '@']) || value.starts_with(['\t', '\r', '\n']));
    let prefix = if dangerous { "'" } else { "" };
    format!("\"{prefix}{}\"", value.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_record_preserves_numbers_and_escapes_structure() {
        assert_eq!(
            csv_record(&["客户", "-12.50", "0", "12.50", "a,b\nc", "say \"hi\""]),
            "\"客户\",\"-12.50\",\"0\",\"12.50\",\"a,b\nc\",\"say \"\"hi\"\"\""
        );
        assert_eq!(csv_record(&[]), "");
        assert_eq!(csv_record(&["", "   "]), "\"\",\"   \"");
    }

    #[test]
    fn csv_record_neutralizes_formulas_and_non_numeric_prefixes() {
        for (value, expected) in [
            (" =HYPERLINK(\"x\")", "\"' =HYPERLINK(\"\"x\"\")\""),
            ("\u{2003}=1+1", "\"'\u{2003}=1+1\""),
            ("+SUM(A1:A2)", "\"'+SUM(A1:A2)\""),
            ("-not-a-number", "\"'-not-a-number\""),
            ("@SUM(A1)", "\"'@SUM(A1)\""),
            ("\ttext", "\"'\ttext\""),
            ("\rtext", "\"'\rtext\""),
            ("\ntext", "\"'\ntext\""),
        ] {
            assert_eq!(csv_record(&[value]), expected);
        }
        assert_eq!(csv_record(&["-12.50%", "-", "+"]), "\"'-12.50%\",\"'-\",\"'+\"");
    }
}
