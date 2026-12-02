macro_rules! format_message {
    (invoice_submission_already_submitted, $($args:tt)*) => {
        ::std::format!("发票已提交但结果读取失败: {error}", $($args)*)
    };
}

pub(crate) use format_message;
