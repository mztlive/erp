//! 带参数的错误文案。

macro_rules! fulfillment_execution {
    (removed_reset_packages_conflict, $($args:tt)*) => {
        ::std::format!("本次调整影响 {} 的 {} 个包裹，请确认重新核对后保存", $($args)*)
    };
}

pub(crate) use fulfillment_execution;

macro_rules! inventory_adjustment {
    (inventory_submission_failed, $($args:tt)*) => {
        ::std::format!("库存调整提交摘要失败: {error}", $($args)*)
    };
    (revision_changed, $($args:tt)*) => {
        ::std::format!("{label}版本已变化，请刷新后重试", $($args)*)
    };
}

pub(crate) use inventory_adjustment;

macro_rules! supply_execution {
    (revision_changed, $($args:tt)*) => {
        ::std::format!("{object}版本已变化，请刷新后重试", $($args)*)
    };
    (serialization_failed, $($args:tt)*) => {
        ::std::format!("调查证据序列化失败: {error}", $($args)*)
    };
    (supplier_command_failed, $($args:tt)*) => {
        ::std::format!("供应商订单交接命令序列化失败: {error}", $($args)*)
    };
}

pub(crate) use supply_execution;
