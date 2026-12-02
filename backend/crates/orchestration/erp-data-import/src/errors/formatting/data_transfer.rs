macro_rules! format_message {
    (collection_missing, $($args:tt)*) => {
        ::std::format!("{} 缺少完整收款资料，请刷新后重新导出", $($args)*)
    };
    (decimal_invalid, $($args:tt)*) => {
        ::std::format!("{label}须为非负数，最多 {scale} 位小数", $($args)*)
    };
    (export_record_exceeded, $($args:tt)*) => {
        ::std::format!("导出超过 {limit} 条记录，请缩小范围", $($args)*)
    };
    (export_task_disallowed, $($args:tt)*) => {
        ::std::format!("单次勾选导出不得超过 {MAX_SELECTED_WORK_ITEMS} 条任务", $($args)*)
    };
    (required_invalid, $($args:tt)*) => {
        ::std::format!("缺少{field}，请返回原业务页面补齐后重新提交", $($args)*)
    };
}

pub(crate) use format_message;
