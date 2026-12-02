macro_rules! format_message {
    (data_item_count_invalid, $($args:tt)*) => {
        ::std::format!("冻结目标数不能超过 {MAX_ITEM_COUNT}", $($args)*)
    };
    (mark_succeeded_task_disallowed, $($args:tt)*) => {
        ::std::format!("任务当前为「{}」，不能标记为完成", $($args)*)
    };
    (record_progress_status_record_disallowed, $($args:tt)*) => {
        ::std::format!("状态 {:?} 不允许记录进度", $($args)*)
    };
    (status_record_disallowed, $($args:tt)*) => {
        ::std::format!("状态 {:?} 不允许记录导入结果", $($args)*)
    };
    (task_disallowed, $($args:tt)*) => {
        ::std::format!("任务当前为「{}」，不能标记为失败", $($args)*)
    };
}

pub(crate) use format_message;
