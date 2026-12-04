//! 严格 submit 工具的 Schema、Responses 准入校验与领域结果转换。
use std::collections::BTreeMap;

use erp_contract::entity::recognition::{ContractExtraction, ContractField, ExtractedField};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::PROMPT_VERSION;

// 列表保留模型返回的重复字段，转换到领域 BTreeMap 前必须拒绝重复。
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Output {
    fields: Vec<Field>,
    conflicts: Vec<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Field {
    field: FieldName,
    value: String,
    page: u32,
    quote: String,
}

// 协议枚举仅用于派生 Schema，领域无需依赖 AI SDK 或 schemars。
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum FieldName {
    ContractNo,
    CustomerName,
    CustomerCreditCode,
    CompanyName,
    CompanyCreditCode,
    SettlementName,
    SettlementCreditCode,
    PaymentTerms,
    InvoiceType,
    TaxPoint,
    SignedAt,
    ValidFrom,
    ValidTo,
    BusinessScope,
}

impl From<FieldName> for ContractField {
    fn from(value: FieldName) -> Self {
        match value {
            FieldName::ContractNo => Self::ContractNo,
            FieldName::CustomerName => Self::CustomerName,
            FieldName::CustomerCreditCode => Self::CustomerCreditCode,
            FieldName::CompanyName => Self::CompanyName,
            FieldName::CompanyCreditCode => Self::CompanyCreditCode,
            FieldName::SettlementName => Self::SettlementName,
            FieldName::SettlementCreditCode => Self::SettlementCreditCode,
            FieldName::PaymentTerms => Self::PaymentTerms,
            FieldName::InvoiceType => Self::InvoiceType,
            FieldName::TaxPoint => Self::TaxPoint,
            FieldName::SignedAt => Self::SignedAt,
            FieldName::ValidFrom => Self::ValidFrom,
            FieldName::ValidTo => Self::ValidTo,
            FieldName::BusinessScope => Self::BusinessScope,
        }
    }
}

pub(super) use crate::errors::openai::DecodeError;

type DecodeResult<T> = std::result::Result<T, DecodeError>;

// 保留任务诊断中的结束原因；已完成但只给出普通文本的响应不视为工具调用。
pub(super) fn finish_reason(response: &Value) -> Option<String> {
    match response["status"].as_str()? {
        "completed" => {
            let has_tool_call = response["output"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["type"] == "function_call"));
            Some(if has_tool_call { "ToolCalls" } else { "Stop" }.into())
        },
        "incomplete" => {
            let reason = response["incomplete_details"]["reason"].as_str().unwrap_or("incomplete");
            Some(
                match reason {
                    "max_output_tokens" => "Length",
                    "content_filter" => "ContentFilter",
                    "" => "incomplete",
                    other => other,
                }
                .into(),
            )
        },
        "queued" | "in_progress" | "" => None,
        status => Some(status.into()),
    }
}

pub(super) fn decode(
    raw: &Value,
    finish_reason: Option<&str>,
    requested: &str,
    provider_id: &str,
) -> DecodeResult<ContractExtraction> {
    let arguments = submit_arguments(raw, finish_reason)?;
    // 直接从实参字符串解析，能够拒绝 JSON 中重复的结构字段。
    let output = serde_json::from_str(arguments).map_err(DecodeError::Deserialize)?;
    let reported = raw["model"].as_str().ok_or(crate::errors::openai::response_envelope())?;
    convert(output, requested, reported, provider_id)
}

fn submit_arguments<'a>(raw: &'a Value, finish_reason: Option<&str>) -> DecodeResult<&'a str> {
    if finish_reason != Some("ToolCalls") {
        return Err(DecodeError::FinishReason(finish_reason.map(str::to_owned)));
    }
    if raw["object"] != "response" || !raw["id"].is_string() || !raw["created_at"].is_u64() {
        return Err(crate::errors::openai::response_envelope());
    }
    if raw["status"] != "completed" || !raw["error"].is_null() || !raw["incomplete_details"].is_null() {
        return Err(DecodeError::ResponseState {
            status: Box::new(raw["status"].clone()),
            error: Box::new(raw["error"].clone()),
            incomplete: Box::new(raw["incomplete_details"].clone()),
        });
    }

    let output = raw["output"].as_array().ok_or(crate::errors::openai::output_array())?;
    let mut submitted = None;
    for (index, item) in output.iter().enumerate() {
        match item["type"].as_str() {
            Some("reasoning") if valid_reasoning(item) => {},
            Some("function_call")
                if submitted.is_none()
                    && item["name"] == "submit"
                    && item["status"] == "completed"
                    && item["call_id"].is_string()
                    && item.get("id").is_none_or(Value::is_string) =>
            {
                let arguments =
                    item["arguments"].as_str().ok_or(crate::errors::openai::submit_arguments_string())?;
                limit("submit_argument_bytes", arguments.len(), 256_000)?;
                submitted = Some(arguments);
            },
            _ => {
                return Err(DecodeError::OutputItem {
                    index,
                    kind: Box::new(item["type"].clone()),
                    status: Box::new(item["status"].clone()),
                });
            },
        }
    }
    submitted.ok_or_else(crate::errors::openai::output_missing_submit_call)
}

fn valid_reasoning(item: &Value) -> bool {
    item["id"].is_string()
        && (item["status"].is_null() || item["status"] == "completed")
        && item.get("summary").is_none_or(|summary| {
            summary.as_array().is_some_and(|entries| {
                entries.iter().all(|entry| entry["type"] == "summary_text" && entry["text"].is_string())
            })
        })
        && ["encrypted_content", "signature"]
            .into_iter()
            .all(|key| item[key].is_null() || item[key].is_string())
}

// 通过协议校验后，将已反序列化的字段值、页码、引用和冲突转成领域结果，并记录供应商标识、请求与报告模型及协议版本。
// 拒绝空值、重复字段、超出 1–200 的页码以及超限字段、冲突或总 JSON（256000 字节）；报告模型须为 1–96 字节的 ASCII 可见字符。
pub(super) fn convert(
    output: Output,
    requested: &str,
    reported: &str,
    provider_id: &str,
) -> DecodeResult<ContractExtraction> {
    if reported.is_empty() || reported.len() > 96 || !reported.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(DecodeError::Model(reported.to_owned()));
    }
    let version =
        format!("protocol=responses;requested={requested};reported={reported};prompt={PROMPT_VERSION}");

    limit("fields_count", output.fields.len(), 14)?;
    limit("conflicts_count", output.conflicts.len(), 32)?;
    for conflict in &output.conflicts {
        limit("conflict_bytes", conflict.len(), 2048)?;
    }

    let mut fields = BTreeMap::new();
    for field in output.fields {
        let name = ContractField::from(field.field);
        if field.value.trim().is_empty() {
            return Err(DecodeError::Field { field: name, reason: crate::errors::openai::VALUE_EMPTY });
        }
        limit("field.value_bytes", field.value.len(), 4096)?;
        limit("field.quote_bytes", field.quote.len(), 8192)?;
        if !(1..=200).contains(&field.page) {
            return Err(DecodeError::Field { field: name, reason: crate::errors::openai::PAGE_WITHIN });
        }
        let evidence = ExtractedField { value: field.value, page: field.page, quote: field.quote };
        if fields.insert(name, evidence).is_some() {
            return Err(DecodeError::Duplicate(name));
        }
    }

    let extraction =
        ContractExtraction { provider: provider_id.into(), version, fields, conflicts: output.conflicts };
    limit("extraction_bytes", serde_json::to_vec(&extraction)?.len(), 256_000)?;
    Ok(extraction)
}

fn limit(path: &'static str, actual: usize, maximum: usize) -> DecodeResult<()> {
    if actual > maximum {
        return Err(DecodeError::Limit { path, actual, maximum });
    }
    Ok(())
}
