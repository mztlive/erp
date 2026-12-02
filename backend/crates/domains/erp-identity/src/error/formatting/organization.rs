macro_rules! format_message {
    (configuration_owner_not_configured, $($args:tt)*) => {
        ::std::format!("{}未配置有效负责人，请在组织与人员中设置负责人", $($args)*)
    };
    (leader_on_path_invalid, $($args:tt)*) => {
        ::std::format!("申请人没有所属{label}，请检查组织配置或审批流程", $($args)*)
    };
}

pub(crate) use format_message;
