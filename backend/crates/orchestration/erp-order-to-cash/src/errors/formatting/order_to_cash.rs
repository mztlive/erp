macro_rules! format_message {
    (approval_unsupported, $($args:tt)*) => {
        ::std::format!("该{}不支持此审批操作，请从对应审批待办办理", $($args)*)
    };
}

pub(crate) use format_message;
