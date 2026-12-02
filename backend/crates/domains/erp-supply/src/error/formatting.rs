//! 带参数的错误文案。

macro_rules! delivery_template {
    (template_invalid, $($args:tt)*) => {
        ::std::format!("一次最多为 {MAX_ASSIGN_OFFERINGS} 条供给指定模板", $($args)*)
    };
}

pub(crate) use delivery_template;

macro_rules! portal {
    (value_trim_len_invalid, $($args:tt)*) => {
        ::std::format!("{name}为空或超出长度", $($args)*)
    };
}

pub(crate) use portal;

macro_rules! shared {
    (required_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (shared_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}过长", $($args)*)
    };
}

pub(crate) use shared;

macro_rules! supplier_fulfillment {
    (command_serialization_failed, $($args:tt)*) => {
        ::std::format!("命令指纹序列化失败: {error}", $($args)*)
    };
    (parse_positive_version_invalid, $($args:tt)*) => {
        ::std::format!("{field}必须为正整数字符串", $($args)*)
    };
    (result_serialization_failed, $($args:tt)*) => {
        ::std::format!("调查结果序列化失败: {error}", $($args)*)
    };
    (serialization_failed, $($args:tt)*) => {
        ::std::format!("调查意图序列化失败: {error}", $($args)*)
    };
    (supplier_connection_missing, $($args:tt)*) => {
        ::std::format!("供应商连接缺少能力：{}", $($args)*)
    };
    (task_serialization_failed, $($args:tt)*) => {
        ::std::format!("任务完成证据序列化失败: {error}", $($args)*)
    };
}

pub(crate) use supplier_fulfillment;

macro_rules! supplier_offering {
    (date_invalid, $($args:tt)*) => {
        ::std::format!("非法业务日期: {value}", $($args)*)
    };
    (expected_net_net_to_decimal_invalid, $($args:tt)*) => {
        ::std::format!("{label}供给价含税/不含税换算不一致", $($args)*)
    };
    (gross_to_decimal_is_sign_negative_invalid, $($args:tt)*) => {
        ::std::format!("{label}供给价不能为负", $($args)*)
    };
    (parse_minimum_order_quantity_invalid, $($args:tt)*) => {
        ::std::format!("非法集采起订量: {value}", $($args)*)
    };
    (parse_unit_price_invalid, $($args:tt)*) => {
        ::std::format!("非法{label}: {value}", $($args)*)
    };
    (quantity_invalid, $($args:tt)*) => {
        ::std::format!("非法数量: {value}", $($args)*)
    };
    (serialization_command_failed, $($args:tt)*) => {
        ::std::format!("序列化供给命令指纹失败: {error}", $($args)*)
    };
    (tax_rate_invalid, $($args:tt)*) => {
        ::std::format!("非法进项税率: {raw}", $($args)*)
    };
    (values_len_max_count_invalid, $($args:tt)*) => {
        ::std::format!("{label}最多 {max_count} 项", $($args)*)
    };
}

pub(crate) use supplier_offering;

macro_rules! supplier_settlement {
    (data_scope_changed, $($args:tt)*) => {
        ::std::format!("DATA_SCOPE_CHANGED：{}", $($args)*)
    };
    (date_invalid, $($args:tt)*) => {
        ::std::format!("{field}不是合法业务日期", $($args)*)
    };
    (selection_submission_mismatch, $($args:tt)*) => {
        ::std::format!("当前选择的{object_name}与提交的单据不一致，请返回列表重新选择", $($args)*)
    };
    (source_revision_required, $($args:tt)*) => {
        ::std::format!("来源版本必须高于当前版本 {}", $($args)*)
    };
    (source_settlement_blocked, $($args:tt)*) => {
        ::std::format!("对账来源遗漏结算周期内完成或退款明细（{}），请核对后重试", $($args)*)
    };
    (tax_amount_required, $($args:tt)*) => {
        ::std::format!("{field}必须满足含税等于不含税加税额", $($args)*)
    };
    (value_len_bytes_invalid, $($args:tt)*) => {
        ::std::format!("{field}必须是64位十六进制摘要", $($args)*)
    };
    (value_to_decimal_invalid, $($args:tt)*) => {
        ::std::format!("{field}不得为负", $($args)*)
    };
}

pub(crate) use supplier_settlement;
