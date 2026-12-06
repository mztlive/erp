//! 标准 CSV 用例目录解析与契约校验。

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const HEADER: [&str; 7] =
    ["case_id", "title", "method", "url", "payload", "expected_status", "expected_result"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    pub module: String,
    pub id: String,
    pub title: String,
    pub method: String,
    pub url: String,
    pub payload: String,
    pub expected_status: u16,
    pub expected_result: String,
}

/// 加载并校验 `docs/api-integration-cases` 下全部 CSV 用例清单。
pub fn load(directory: &Path) -> Result<Vec<Case>, String> {
    let mut paths = Vec::<PathBuf>::new();
    for entry in fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))? {
        let path = entry.map_err(|error| format!("{}: {error}", directory.display()))?.path();
        if path.extension().is_some_and(|extension| extension == "csv") {
            paths.push(path);
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err(format!("{}: 未找到用例 CSV", directory.display()));
    }

    let mut cases = Vec::new();
    let mut identifiers = HashSet::new();
    for path in paths {
        let module = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| {
                !stem.is_empty()
                    && stem
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            })
            .ok_or_else(|| format!("{}: 无效的模块名", path.display()))?;
        let source = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let parsed = parse(module, &source).map_err(|error| format!("{}: {error}", path.display()))?;
        for case in parsed {
            if !identifiers.insert(case.id.clone()) {
                return Err(format!("{}: 重复用例 ID {}", path.display(), case.id));
            }
            cases.push(case);
        }
    }
    Ok(cases)
}

pub fn parse(module: &str, source: &str) -> Result<Vec<Case>, String> {
    let trimmed = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(false)
        .trim(csv::Trim::None)
        .from_reader(trimmed.as_bytes());

    let headers = reader.headers().map_err(|error| format!("表头: {error}"))?;
    if !headers.iter().eq(HEADER) {
        return Err(format!("表头须为 {}", HEADER.join(",")));
    }

    let mut cases = Vec::new();
    for (idx, result) in reader.records().enumerate() {
        let row_num = idx + 2;
        let record = result.map_err(|error| format!("第 {row_num} 条记录: {error}"))?;
        let fields: Vec<String> = record.iter().map(str::to_owned).collect();
        let case = parse_case(module, fields).map_err(|error| format!("第 {row_num} 条记录: {error}"))?;
        cases.push(case);
    }
    if cases.is_empty() {
        return Err("缺少用例行".to_string());
    }
    Ok(cases)
}

fn parse_case(module: &str, fields: Vec<String>) -> Result<Case, String> {
    let [id, title, method, url, payload, status, expected_result]: [String; 7] =
        fields.try_into().map_err(|fields: Vec<String>| format!("需要 7 列，实际为 {} 列", fields.len()))?;
    if !id
        .strip_prefix("TC_")
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(format!("无效的用例 ID {id:?}"));
    }
    if title.trim().is_empty() || expected_result.trim().is_empty() {
        return Err(format!("{id}: 用例标题和预期结果均不能为空"));
    }
    if !matches!(
        method.as_str(),
        "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE" | "OPTIONS" | "TRACE" | "CONNECT"
    ) {
        return Err(format!("{id}: 不支持的 HTTP 方法 {method:?}"));
    }
    if !url.starts_with('/') || url.starts_with("//") || url.chars().any(invalid_url_character) {
        return Err(format!("{id}: HTTP 路径须以 / 开头并且不能带主机或片段: {url:?}"));
    }
    let expected_status = status
        .parse::<u16>()
        .ok()
        .filter(|value| status.len() == 3 && (100..600).contains(value))
        .ok_or_else(|| format!("{id}: 无效的 HTTP 状态 {status:?}"))?;

    Ok(Case { module: module.to_string(), id, title, method, url, payload, expected_status, expected_result })
}

fn invalid_url_character(character: char) -> bool {
    character.is_whitespace() || character.is_control() || matches!(character, '#' | '\\')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_quoted_fields_and_preserves_multiline_content() {
        let text = format!(
            "{}\r\nTC_001,标题,POST,/admin/example,\"{{\"\"a\"\":\"\"1,2\"\"}}\",200,\"第一行\r\n第二行\"\r\n",
            HEADER.join(",")
        );
        let cases = parse("example", &text).unwrap();
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].payload, r#"{"a":"1,2"}"#);
        assert_eq!(cases[0].expected_result, "第一行\r\n第二行");
    }

    #[test]
    fn rejects_invalid_columns_urls_and_statuses() {
        for row in [
            "TC_001,标题,GET,/a,,200,结果,额外列",
            "TC_001,标题,GET,/a,,200",
            "TC_001,标题,GET,http://example.com/a,,200,结果",
            "TC_001,标题,GET,//evil.example/a,,200,结果",
            "TC_001,标题,GET,/a,,99,结果",
            "BAD_001,标题,GET,/a,,200,结果",
        ] {
            assert!(parse("example", &format!("{}\n{row}", HEADER.join(","))).is_err(), "{row}");
        }
    }
}
