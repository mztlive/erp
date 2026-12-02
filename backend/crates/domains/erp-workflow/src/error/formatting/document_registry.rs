macro_rules! format_message {
    (normalize_status_code_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (status_required, $($args:tt)*) => {
        ::std::format!("{label}必须是稳定状态代码（大写字母/数字/下划线）", $($args)*)
    };
    (try_from_code_invalid, $($args:tt)*) => {
        ::std::format!("未登记单据类型: {code}", $($args)*)
    };
    (workflow_action_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}过长", $($args)*)
    };
}

pub(crate) use format_message;
