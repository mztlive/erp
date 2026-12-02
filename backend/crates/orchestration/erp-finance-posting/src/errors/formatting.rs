//! 带参数的错误文案。

macro_rules! finance_posting {
    (invoice_submission_already_submitted, $($args:tt)*) => {
        ::std::format!("发票已提交但结果读取失败: {error}", $($args)*)
    };
}

pub(crate) use finance_posting;
