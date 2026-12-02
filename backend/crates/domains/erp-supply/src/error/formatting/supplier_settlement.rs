macro_rules! format_message {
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

pub(crate) use format_message;
