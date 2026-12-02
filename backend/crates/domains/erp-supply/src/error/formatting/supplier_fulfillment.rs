macro_rules! format_message {
    (command_serialization_failed, $($args:tt)*) => {
        ::std::format!("命令指纹序列化失败: {error}", $($args)*)
    };
    (parse_positive_version_invalid, $($args:tt)*) => {
        ::std::format!("{field}必须为正整数字符串", $($args)*)
    };
    (result_serialization_failed, $($args:tt)*) => {
        ::std::format!("调查结果序列化失败: {error}", $($args)*)
    };
    (serialization_failed, $($args:tt)*) => {
        ::std::format!("调查意图序列化失败: {error}", $($args)*)
    };
    (supplier_connection_missing, $($args:tt)*) => {
        ::std::format!("供应商连接缺少能力：{}", $($args)*)
    };
    (task_serialization_failed, $($args:tt)*) => {
        ::std::format!("任务完成证据序列化失败: {error}", $($args)*)
    };
}

pub(crate) use format_message;
