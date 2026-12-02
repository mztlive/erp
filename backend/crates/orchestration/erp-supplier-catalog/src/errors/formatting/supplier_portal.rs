macro_rules! format_message {
    (command_receipt_corrupt, $($args:tt)*) => {
        ::std::format!("门户命令回执结果损坏: {error}", $($args)*)
    };
    (handle_unavailable, $($args:tt)*) => {
        ::std::format!("申请处理资格无法确认：{error}", $($args)*)
    };
}

pub(crate) use format_message;
