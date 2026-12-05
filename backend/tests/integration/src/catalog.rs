use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const HEADER: [&str; 7] =
    ["case_id", "title", "method", "url", "payload", "expected_status", "expected_result"];

#[derive(Debug)]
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

impl Case {
    pub fn fingerprint_bytes(&self) -> Vec<u8> {
        let status = self.expected_status.to_string();
        let fields = [
            self.module.as_str(),
            &self.id,
            &self.title,
            &self.method,
            &self.url,
            &self.payload,
            &status,
            &self.expected_result,
        ];
        let mut bytes = Vec::new();
        for field in fields {
            bytes.extend_from_slice(&(field.len() as u64).to_be_bytes());
            bytes.extend_from_slice(field.as_bytes());
        }
        bytes
    }
}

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

fn parse(module: &str, source: &str) -> Result<Vec<Case>, String> {
    let mut csv = Csv { source: source.strip_prefix('\u{feff}').unwrap_or(source), offset: 0 };
    let header = csv.record().map_err(|error| format!("表头: {error}"))?;
    if !header.iter().map(String::as_str).eq(HEADER) {
        return Err(format!("表头须为 {}", HEADER.join(",")));
    }

    let mut cases = Vec::new();
    while !csv.at_end() {
        let record = cases.len() + 2;
        let fields = csv.record().map_err(|error| format!("第 {record} 条记录: {error}"))?;
        let case = parse_case(module, fields).map_err(|error| format!("第 {record} 条记录: {error}"))?;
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

struct Csv<'a> {
    source: &'a str,
    offset: usize,
}

impl Csv<'_> {
    fn at_end(&self) -> bool {
        self.offset == self.source.len()
    }

    fn next_byte(&self) -> Option<u8> {
        self.source.as_bytes().get(self.offset).copied()
    }

    fn record(&mut self) -> Result<Vec<String>, &'static str> {
        let mut fields = Vec::new();
        loop {
            fields.push(self.field()?);
            match self.next_byte() {
                Some(b',') => self.offset += 1,
                Some(b'\n') => {
                    self.offset += 1;
                    return Ok(fields);
                },
                Some(b'\r') if self.source.as_bytes().get(self.offset + 1) == Some(&b'\n') => {
                    self.offset += 2;
                    return Ok(fields);
                },
                None => return Ok(fields),
                Some(_) => return Err("字段后应为逗号或换行"),
            }
        }
    }

    fn field(&mut self) -> Result<String, &'static str> {
        if self.next_byte() == Some(b'"') {
            self.offset += 1;
            return self.quoted_field();
        }

        let start = self.offset;
        while let Some(byte) = self.next_byte() {
            match byte {
                b',' | b'\r' | b'\n' => break,
                b'"' => return Err("未加引号的字段包含引号"),
                _ => self.offset += 1,
            }
        }
        Ok(self.source[start..self.offset].to_string())
    }

    fn quoted_field(&mut self) -> Result<String, &'static str> {
        let mut value = String::new();
        loop {
            let rest = &self.source[self.offset..];
            let end = rest.find('"').ok_or("带引号的字段未关闭")?;
            value.push_str(&rest[..end]);
            self.offset += end + 1;
            if self.next_byte() != Some(b'"') {
                return Ok(value);
            }
            value.push('"');
            self.offset += 1;
        }
    }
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
    fn rejects_split_fields_and_trailing_junk() {
        for row in [
            "TC_001,标题,GET,/a,,200,结果,额外列",
            "TC_001,标题,GET,/a,,200,\"结果\"额外字符",
            "TC_001,标题,GET,/a,,200,\"未关闭",
            "TC_001,标题,GET,/a,,200,未\"转义",
        ] {
            assert!(parse("example", &format!("{}\n{row}", HEADER.join(","))).is_err());
        }
    }

    #[test]
    fn fingerprints_equivalent_quoting_identically() {
        let header = HEADER.join(",");
        let plain = parse("example", &format!("{header}\nTC_001,标题,GET,/a,,200,结果")).unwrap();
        let quoted =
            parse("example", &format!("{header}\r\nTC_001,\"标题\",GET,/a,\"\",200,结果\r\n")).unwrap();
        assert_eq!(plain[0].fingerprint_bytes(), quoted[0].fingerprint_bytes());
    }
}
