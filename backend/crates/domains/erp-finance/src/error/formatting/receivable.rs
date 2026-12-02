macro_rules! format_message {
    (amount_scope_out_of_range, $($args:tt)*) => {
        ::std::format!("差额绝对金额超出合法范围：{absolute}", $($args)*)
    };
}

pub(crate) use format_message;
