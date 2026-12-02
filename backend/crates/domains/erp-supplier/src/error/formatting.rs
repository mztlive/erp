//! 带参数的错误文案。

macro_rules! authorization {
    (field_invalid, $($args:tt)*) => {
        ::std::format!("授权责任字段{field}类型无效", $($args)*)
    };
}

pub(crate) use authorization;

macro_rules! import {
    (cell_index_invalid, $($args:tt)*) => {
        ::std::format!("缺少{label}", $($args)*)
    };
}

pub(crate) use import;

macro_rules! supplier {
    (create_supplier_required, $($args:tt)*) => {
        ::std::format!("创建供应商时{field}不能为空", $($args)*)
    };
    (data_scope_changed_detail, $($args:tt)*) => {
        ::std::format!("DATA_SCOPE_CHANGED：{detail}", $($args)*)
    };
    (normalize_code_list_invalid, $($args:tt)*) => {
        ::std::format!("不支持所选的{field}，请重新选择", $($args)*)
    };
    (required_create_identity_create_supplier_required, $($args:tt)*) => {
        ::std::format!("创建供应商时{field}不能为空", $($args)*)
    };
    (required_update_version_supplier_revision_required, $($args:tt)*) => {
        ::std::format!("修订供应商时{object}版本不能为空", $($args)*)
    };
    (serialization_failed, $($args:tt)*) => {
        ::std::format!("{label}序列化失败: {error}", $($args)*)
    };
    (supplier_command_failed, $($args:tt)*) => {
        ::std::format!("供应商命令序列化失败: {error}", $($args)*)
    };
    (supplier_revision_required, $($args:tt)*) => {
        ::std::format!("修订供应商时{object}版本不能为空", $($args)*)
    };
}

pub(crate) use supplier;
