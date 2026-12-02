//! 带参数的错误文案。

macro_rules! supplier_portal {
    (command_receipt_corrupt, $($args:tt)*) => {
        ::std::format!("门户命令回执结果损坏: {error}", $($args)*)
    };
    (handle_unavailable, $($args:tt)*) => {
        ::std::format!("申请处理资格无法确认：{error}", $($args)*)
    };
}

pub(crate) use supplier_portal;

macro_rules! supply_governance {
    (connection_failed, $($args:tt)*) => {
        ::std::format!("连接检查失败：{}", $($args)*)
    };
    (deployment_blocked, $($args:tt)*) => {
        ::std::format!("{}: {}", $($args)*)
    };
}

pub(crate) use supply_governance;
