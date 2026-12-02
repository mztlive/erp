macro_rules! format_message {
    (system_name_mismatch, $($args:tt)*) => {
        ::std::format!("该信用代码已登记在系统主体档案“{}”下，与本次填写的公司名称“{}”不一致。请核对合同原文；填写有误请修改导入信息，已有档案有误请联系管理员核实更正", $($args)*)
    };
}

pub(crate) use format_message;
