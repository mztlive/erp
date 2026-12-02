macro_rules! format_message {
    (configuration_owner_not_configured, $($args:tt)*) => {
        ::std::format!("{}未配置{}责任人，也未配置默认负责人", $($args)*)
    };
    (id_invalid, $($args:tt)*) => {
        ::std::format!("{label}筛选项不能为空，请重新选择", $($args)*)
    };
    (id_len_invalid, $($args:tt)*) => {
        ::std::format!("{label}筛选项长度超限，请重新选择", $($args)*)
    };
    (ids_len_invalid, $($args:tt)*) => {
        ::std::format!("{label}筛选最多 100 项", $($args)*)
    };
    (matched_next_invalid, $($args:tt)*) => {
        ::std::format!("{}存在重复启用责任规则，请先停用冲突规则", $($args)*)
    };
    (owner_not_found, $($args:tt)*) => {
        ::std::format!("{}负责人账号不存在，请重新选择", $($args)*)
    };
    (owner_permission_missing, $($args:tt)*) => {
        ::std::format!("{}负责人缺少完整执行权限，请先调整财务角色或重新选择", $($args)*)
    };
    (owner_return_missing, $($args:tt)*) => {
        ::std::format!("{}负责人缺少退货处理权限，请调整财务责任配置", $($args)*)
    };
    (owner_unavailable, $($args:tt)*) => {
        ::std::format!("{}负责人账号不可用，请重新选择", $($args)*)
    };
    (resolve_finance_responsibility_blocked, $($args:tt)*) => {
        ::std::format!("{}，请先维护财务责任配置", $($args)*)
    };
    (selection_required, $($args:tt)*) => {
        ::std::format!("精确{}责任规则必须选择{}", $($args)*)
    };
}

pub(crate) use format_message;
