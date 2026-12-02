//! 带参数的错误文案。

macro_rules! contract {
    (data_scope_changed_detail, $($args:tt)*) => {
        ::std::format!("DATA_SCOPE_CHANGED：{detail}", $($args)*)
    };
}

pub(crate) use contract;

macro_rules! recognition {
    (system_name_mismatch, $($args:tt)*) => {
        ::std::format!("该信用代码已登记在系统主体档案“{}”下，与本次填写的公司名称“{}”不一致。请核对合同原文；填写有误请修改导入信息，已有档案有误请联系管理员核实更正", $($args)*)
    };
}

pub(crate) use recognition;

macro_rules! template {
    (required_value_chars_invalid, $($args:tt)*) => {
        ::std::format!("{label}{}且不超过 256 字", $($args)*)
    };
}

pub(crate) use template;
