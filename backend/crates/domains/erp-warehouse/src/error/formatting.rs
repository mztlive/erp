//! 带参数的错误文案。

macro_rules! warehouse {
    (handler_not_found, $($args:tt)*) => {
        ::std::format!("{label}经办人账号不存在或已停用，请重新选择", $($args)*)
    };
    (handler_permission_missing, $($args:tt)*) => {
        ::std::format!("{label}经办人缺少对应操作权限，请先调整角色或重新选择", $($args)*)
    };
    (handler_unavailable, $($args:tt)*) => {
        ::std::format!("{label}经办人账号不可用，请重新选择", $($args)*)
    };
}

pub(crate) use warehouse;
