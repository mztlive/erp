//! 集成异常、供应商连接和商品同步失败的脱敏提示。

use erp_integration::entity::integration_ops::ErrorClass;

const CATALOG_SCOPE_UNCONFIRMED: &str = "无法确认供应商授权的商品范围，请核对授权；未按缺项撤回商品";

fn connection_failure_note(code: Option<&str>, fallback: &'static str) -> &'static str {
    match code {
        Some("JD_VOP_TOKEN_UNAVAILABLE") => "无法使用供应商连接的授权，请联系管理员核对当前授权",
        Some("TOKEN_EXPIRED") => "供应商连接的授权已失效，请联系管理员检查并更新授权",
        Some("TECHNICAL_CONFIG_CHANGED" | "CATALOG_CONTEXT_CHANGED") => {
            "供应商连接设置在处理期间发生变更，请核对当前设置和任务进度后再决定是否重新发起"
        },
        Some("CATALOG_SYNC_ADAPTER_UNAVAILABLE") => "当前供应商连接不支持商品同步，请联系管理员核对连接设置",
        Some("SUPPLIER_CONNECTOR_UNAVAILABLE") => "当前供应商连接不可用，请联系管理员核对连接设置",
        Some("CATALOG_DATA_INVALID" | "DGSS_MAPPING" | "JD_VOP_MAPPING_INVALID") => {
            "供应商商品资料不完整或不匹配，请核对商品及规格资料"
        },
        Some("CATALOG_SCOPE_PROOF_REQUIRED") => CATALOG_SCOPE_UNCONFIRMED,
        Some("OUTCOME_UNKNOWN") => "本次处理结果尚未确认，请先查询任务状态，勿重复发起",
        _ => fallback,
    }
}

/// 按供应商连接任务的错误码返回脱敏提示。
pub fn connection_job_failure_note(summary: &str) -> String {
    let code = summary.split_once(':').map(|(code, _)| code.trim());
    connection_failure_note(code, "供应商连接任务未完成，请查看任务进度；如仍失败，请联系管理员").into()
}

pub(crate) fn integration_attempt_note(class: ErrorClass, summary: &str) -> String {
    if let Some(action) = summary.strip_prefix("w29_action=") {
        let outcome = action.split(';').find_map(|field| field.strip_prefix("outcome="));
        return match outcome {
            Some("TERMINAL_EVIDENCE_FOUND") => "已查到最终处理结果，请核对凭据后继续处理",
            Some("NO_RESULT_CONFIRMED") => "已核实原操作未产生结果，请从原异常待办处理",
            Some("RESULT_UNKNOWN") => "尚未确认对方是否已处理，请先核对原操作结果，勿重复发起",
            Some("REPLAY_ACCEPTED") => "对方已受理重新处理，请查看原操作进度，勿重复发起",
            Some("REATTRIBUTED") => "已调整业务归属，请核对当前归属",
            Some("EVIDENCE_LINKED") => "已关联补办记录，请核对相关凭据",
            Some("EVIDENCE_ADDED") => "已补充凭据，请在原异常待办中查看",
            Some("CONFIRMED_NO_ERROR") => "已核实原操作无误",
            Some("CONFIRMED_VALID_DIFFERENCE") => "已核实该差异属实，请查看核对记录",
            _ => "已记录本次处理，请查看原异常待办",
        }
        .into();
    }
    let fallback = match class {
        ErrorClass::CapabilityGap => "对方系统不支持这项操作，请联系管理员核对业务设置",
        ErrorClass::MappingError => "两边的业务资料无法对应，请核对相关单据或商品资料",
        ErrorClass::BusinessRejected => "对方未受理这项操作，请核对单据和业务条件",
        ErrorClass::TransientFailure => "本次处理暂未完成，请稍后查看处理进度",
        ErrorClass::ResultUnknown => "尚未确认对方是否已处理，请先核对原操作结果，勿重复发起",
        ErrorClass::AuthSignature => "对方未通过连接身份验证，请联系管理员核对授权设置",
        ErrorClass::RateLimited => "对方处理请求过多，请稍后查看处理进度",
        ErrorClass::OutOfOrder => "收到的业务更新顺序有误，请核对原单据的最新状态",
    };
    let code = summary.split_once(':').map(|(code, _)| code.trim());
    connection_failure_note(code, fallback).into()
}

// 依据固定错误分类返回可执行且安全的下一步。
//
// 调用参数：
// * `error_class` - 错误分类
//
// 返回不泄露内部实现的处理指引。
pub(crate) fn integration_error_next_step(error_class: ErrorClass) -> &'static str {
    match error_class {
        ErrorClass::CapabilityGap => "请确认对方是否支持这项操作；如不支持，请联系经办人转人工处理",
        ErrorClass::MappingError => "请核对并修正两边的单据或商品对应关系，再重新处理原记录",
        ErrorClass::BusinessRejected => "请核对拒绝原因并修正业务资料，再重新提交",
        ErrorClass::TransientFailure | ErrorClass::RateLimited => {
            "请核对最近处理结果，再从原异常待办重试，不要新建单据"
        },
        ErrorClass::ResultUnknown => "请先查询原操作结果，确认未处理后再重新发起",
        ErrorClass::AuthSignature => "请联系管理员核对连接授权，验证通过后再重试",
        ErrorClass::OutOfOrder => "请补齐此前缺少的业务记录并确认先后顺序，再重新处理",
    }
}

/// 生成跳过商品的脱敏提示，只保留可验证的商品位置。
pub fn skipped_item_note(sample: &str) -> String {
    let fallback = "供应商有一项商品资料未能同步，请核对供应商商品及规格资料";
    if sample == "商品池授权范围需要核实；已保留本次观察，未按缺项撤回商品" {
        return CATALOG_SCOPE_UNCONFIRMED.into();
    }
    let Some((position, details)) = sample.split_once('：') else { return fallback.into() };
    let code = details.split_once('：').map(|(code, _)| code);
    let note = connection_failure_note(code, fallback);
    if let Some(sku) = position
        .strip_prefix("京东 SKU ")
        .filter(|sku| !sku.is_empty() && sku.len() <= 32 && sku.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return format!("京东商品规格 {sku}：{note}");
    }
    if let Some((page, product)) = position.strip_prefix("第 ").and_then(|value| value.split_once(" 页第 "))
        && let Some((product, suffix)) = product.split_once(" 个商品")
        && let (Ok(page), Ok(product)) = (page.parse::<u32>(), product.parse::<u32>())
    {
        let item = format!("第 {page} 页第 {product} 个商品");
        let spec = suffix
            .strip_prefix("第 ")
            .and_then(|value| value.split_once(" 个规格"))
            .and_then(|(spec, _)| spec.parse::<u32>().ok());
        return match spec {
            Some(spec) => format!("{item}第 {spec} 个规格：{note}"),
            None => format!("{item}：{note}"),
        };
    }
    note.into()
}

/// 按供应商连接检查的错误码返回脱敏提示。
pub fn health_check_failure_note(code: Option<&str>) -> String {
    connection_failure_note(code, "供应商连接检查未通过，请核对连接设置；如仍失败，请联系管理员").into()
}
