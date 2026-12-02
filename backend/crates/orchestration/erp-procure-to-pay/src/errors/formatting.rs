//! 带参数的错误文案。

macro_rules! procure_to_pay {
    (authorize_procurement_owner_forbidden, $($args:tt)*) => {
        ::std::format!("采购负责人 {} 无权创建采购单，请调整负责人或联系管理员配置权限", $($args)*)
    };
    (effect_stale_prefix_effect_stale_suffix, $($args:tt)*) => {
        ::std::format!("{EFFECT_STALE_PREFIX}{error}{EFFECT_STALE_SUFFIX}", $($args)*)
    };
    (effect_stale_prefix_message_effect_stale_suffix, $($args:tt)*) => {
        ::std::format!("{EFFECT_STALE_PREFIX}{message}{EFFECT_STALE_SUFFIX}", $($args)*)
    };
    (procurement_inquiry_missing, $($args:tt)*) => {
        ::std::format!("责任采购「{}（{}）」缺少有效的询价处理权限，请管理员检查其采购角色的查看、保存反馈和发布权限后重试", $($args)*)
    };
    (procurement_owner_create_forbidden, $($args:tt)*) => {
        ::std::format!("采购负责人 {owner_user_id} 无权创建采购单，请调整负责人或联系管理员配置权限", $($args)*)
    };
    (procurement_owner_forbidden, $($args:tt)*) => {
        ::std::format!("采购负责人 {owner} 无权创建采购单，请调整负责人或联系管理员配置权限", $($args)*)
    };
    (procurement_owner_login_required, $($args:tt)*) => {
        ::std::format!("采购负责人 {owner} 必须为可登录后台账号", $($args)*)
    };
    (procurement_owner_required, $($args:tt)*) => {
        ::std::format!("采购负责人 {owner_user_id} 必须为可登录后台账号", $($args)*)
    };
    (update_revision_conflict, $($args:tt)*) => {
        ::std::format!("{label}已有更新版本，请刷新核对后再试", $($args)*)
    };
}

pub(crate) use procure_to_pay;
