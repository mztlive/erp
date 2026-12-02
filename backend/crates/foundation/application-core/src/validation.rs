//! 不含输入值的字段校验合同；字段路径与公开原因跨层保留。

use std::collections::BTreeMap;

use validator::{ValidationError, ValidationErrors, ValidationErrorsKind};

/// 可对外展示的字段错误；仅保存规则说明，不保存 validator 的输入参数。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("请修改标记的字段后重新提交")]
pub struct ValidationIssues(BTreeMap<String, String>);

impl ValidationIssues {
    /// 手工校验单个请求字段时记录接口字段路径与可公开的规则说明，不附带原输入或内部细节。
    pub fn field(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self(BTreeMap::from([(path.into(), message.into())]))
    }

    /// 为接口提供按路径定位的字段说明，便于界面标记具体表单项；数组下标从零开始。
    pub fn fields(&self) -> &BTreeMap<String, String> {
        &self.0
    }

    /// 嵌套对象或数组行单独校验后，为每个错误加上父路径（如 `bank_accounts[1]`），使界面能定位到原请求中的字段。
    pub fn at(self, prefix: &str) -> Self {
        Self(self.0.into_iter().map(|(path, message)| (format!("{prefix}.{path}"), message)).collect())
    }
}

impl From<ValidationErrors> for ValidationIssues {
    fn from(errors: ValidationErrors) -> Self {
        let mut fields = BTreeMap::new();
        collect(&errors, "", &mut fields);
        Self(fields)
    }
}

fn collect(errors: &ValidationErrors, prefix: &str, fields: &mut BTreeMap<String, String>) {
    for (field, errors) in errors.errors() {
        let path = if prefix.is_empty() { field.to_string() } else { format!("{prefix}.{field}") };
        match errors {
            ValidationErrorsKind::Field(errors) => {
                let messages = errors.iter().map(rule_message).collect::<Vec<_>>();
                fields.insert(path, messages.join("；"));
            },
            ValidationErrorsKind::Struct(errors) => collect(errors, &path, fields),
            ValidationErrorsKind::List(rows) => {
                for (index, errors) in rows {
                    collect(errors, &format!("{path}[{index}]"), fields);
                }
            },
        }
    }
}

fn rule_message(error: &ValidationError) -> String {
    if let Some(message) = &error.message {
        return message.to_string();
    }

    match error.code.as_ref() {
        "required" | "non_blank" | "non_empty" | "不能为空白" => "不能为空".into(),
        "email" => "请填写有效的邮箱地址".into(),
        "url" => "请填写有效的网址".into(),
        "length" | "range" => {
            let is_length = error.code == "length";
            let number = |key: &str| error.params.get(key).filter(|v| v.is_number()).map(ToString::to_string);
            match (number("min"), number("max"), number("equal")) {
                (_, _, Some(value)) => {
                    if is_length {
                        format!("长度或条数必须为 {value}，请调整")
                    } else {
                        format!("数值必须为 {value}，请修改")
                    }
                },
                (Some(min), None, _) if is_length && min == "1" => "不能为空".into(),
                (Some(min), Some(max), _) => {
                    if is_length {
                        format!("长度或条数须在 {min} 到 {max} 之间，请修改")
                    } else {
                        format!("数值须在 {min} 到 {max} 之间，请修改")
                    }
                },
                (Some(min), None, _) => {
                    if is_length {
                        format!("长度或条数不能少于 {min}，请补充")
                    } else {
                        format!("数值不能小于 {min}，请修改")
                    }
                },
                (None, Some(max), _) => {
                    if is_length {
                        format!("长度或条数不能超过 {max}，请精简")
                    } else {
                        format!("数值不能大于 {max}，请修改")
                    }
                },
                _ => {
                    if is_length {
                        "长度或条数不符合要求，请修改".into()
                    } else {
                        "数值不符合要求，请修改".into()
                    }
                },
            }
        },
        _ => "格式不符合要求，请修改".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_row_path_and_does_not_copy_input_value() {
        let mut error = ValidationError::new("length");
        error.add_param("min".into(), &1);
        error.add_param("value".into(), &"secret-input");
        let mut errors = ValidationErrors::new();
        errors.add("bank_name", error);

        let issues = ValidationIssues::from(errors).at("bank_accounts[1]");
        assert_eq!(issues.fields()["bank_accounts[1].bank_name"], "不能为空");
        assert!(!format!("{issues:?}").contains("secret-input"));
    }

    #[test]
    fn preserves_nested_validator_lists() {
        let mut child = ValidationErrors::new();
        let mut error = ValidationError::new("required");
        error.message = Some("姓名不能为空".into());
        child.add("name", error);

        let errors = ValidationErrors(std::collections::HashMap::from([(
            "contacts".into(),
            ValidationErrorsKind::List(BTreeMap::from([(2, Box::new(child))])),
        )]));
        assert_eq!(ValidationIssues::from(errors).fields()["contacts[2].name"], "姓名不能为空");
    }

    #[test]
    fn formats_length_and_range_messages_naturally() {
        let mut length_bounds = ValidationError::new("length");
        length_bounds.add_param("min".into(), &2);
        length_bounds.add_param("max".into(), &20);
        let mut range_bounds = ValidationError::new("range");
        range_bounds.add_param("min".into(), &1);
        range_bounds.add_param("max".into(), &100);
        let non_blank = ValidationError::new("不能为空白");

        let mut errors = ValidationErrors::new();
        errors.add("title", length_bounds);
        errors.add("count", range_bounds);
        errors.add("remark", non_blank);

        let issues = ValidationIssues::from(errors);
        assert_eq!(issues.fields()["title"], "长度或条数须在 2 到 20 之间，请修改");
        assert_eq!(issues.fields()["count"], "数值须在 1 到 100 之间，请修改");
        assert_eq!(issues.fields()["remark"], "不能为空");
    }
}
