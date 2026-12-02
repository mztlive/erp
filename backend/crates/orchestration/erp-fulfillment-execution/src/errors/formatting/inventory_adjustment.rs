macro_rules! format_message {
    (inventory_submission_failed, $($args:tt)*) => {
        ::std::format!("库存调整提交摘要失败: {error}", $($args)*)
    };
    (revision_changed, $($args:tt)*) => {
        ::std::format!("{label}版本已变化，请刷新后重试", $($args)*)
    };
}

pub(crate) use format_message;
