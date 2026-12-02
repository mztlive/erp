macro_rules! format_message {
    (delete_not_found, $($args:tt)*) => {
        ::std::format!("{label}不存在或已删除，请重新选择", $($args)*)
    };
    (procurement_owner_failed, $($args:tt)*) => {
        ::std::format!("匹配采购负责人失败：同一层级存在多条启用的{rule_label}规则，请联系管理员调整", $($args)*)
    };
    (product_effective_revision_missing, $($args:tt)*) => {
        ::std::format!("商品 {} 缺少生效版本资料，请先维护商品档案", $($args)*)
    };
}

pub(crate) use format_message;
