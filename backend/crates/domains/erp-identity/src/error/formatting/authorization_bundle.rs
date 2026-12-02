macro_rules! format_message {
    (permission_invalid, $($args:tt)*) => {
        ::std::format!("未登记的权限：{permission}", $($args)*)
    };
    (staff_batch_missing, $($args:tt)*) => {
        ::std::format!("人员 {} 在批次完成后缺少 {required}", $($args)*)
    };
    (staff_save_missing, $($args:tt)*) => {
        ::std::format!("人员 {} 已保存的 {required} 范围缺少当前动作资格，请先治理后导出", $($args)*)
    };
}

pub(crate) use format_message;
