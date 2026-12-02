//! 权限目录与路由解析构建期诊断。

use std::path::Path;

use erp_permissions::Permission;

pub(crate) const ROUTE_FILE_NAME_NOT_UTF8: &str = "路由文件名必须为 UTF-8";
pub(crate) const ROUTE_PATH_NOT_LITERAL: &str = "路由路径必须是字符串字面量";
pub(crate) const ROUTE_HANDLER_MISSING: &str = "路由必须指定处理器";
pub(crate) const MERGED_ROUTE_MISSING: &str = "merge 缺少路由";
pub(crate) const ROUTE_FUNCTION_NAME_MISSING: &str = "缺少函数名";
pub(crate) const ROUTE_PERMISSION_MISSING: &str = "缺少权限定义";
pub(crate) const MARKED_ROUTE_MISSING: &str = "缺少目录标记对应的路由";
pub(crate) const ROUTE_WRAPPER_ARGUMENT_MISSING: &str = "路由包装器缺少参数";
pub(crate) const ROUTE_PERMISSION_NOT_CONSTANT: &str = "路由必须直接引用显式权限常量";
pub(crate) const ROUTE_PERMISSION_PREFIX_MISSING: &str = "权限引用必须使用 permissions:: 前缀";

pub(crate) fn route_source_error(path: &Path, error: &str) -> String {
    format!("{}: {error}", path.display())
}

pub(crate) fn unregistered_protected_route_module(module: &str) -> String {
    format!("受保护路由模块 {module} 未登记到权限生成清单")
}

pub(crate) fn duplicate_permission_module(module: &str) -> String {
    format!("重复的权限模块 {module}")
}

pub(crate) fn permission_presentation_missing(name: &str) -> String {
    format!("权限 {name} 缺少展示信息")
}

pub(crate) fn inconsistent_permission_group(group: &str) -> String {
    format!("权限分组 {group} 的说明不一致")
}

pub(crate) fn duplicate_permission_definition(symbol: &str) -> String {
    format!("重复的权限定义 {symbol}")
}

pub(crate) fn route_permission_unregistered(method: &str, path: &str, symbol: &str) -> String {
    format!("{method} {path} 引用了未登记的权限 {symbol}")
}

pub(crate) fn route_permission_binding_missing(method: &str, path: &str) -> String {
    format!("{method} {path} 缺少显式权限绑定")
}

pub(crate) fn presentation_permission_unregistered(permission: &Permission) -> String {
    format!("接口展示引用了未登记权限 {permission}")
}

pub(crate) fn duplicate_route_presentation(method: &str, path: &str) -> String {
    format!("接口展示字段重复登记：{method} {path}")
}

pub(crate) fn presentation_route_missing(method: &str, path: &str) -> String {
    format!("接口展示引用了不存在的受保护路由：{method} {path}")
}

pub(crate) fn invalid_route_handler(path: &str) -> String {
    format!("路由 {path} 使用了无法解析的处理器表达式")
}

pub(crate) fn route_handler_not_path(path: &str) -> String {
    format!("路由 {path} 的处理器必须是函数路径")
}

pub(crate) fn invalid_permission_marker(path: &str) -> String {
    format!("路由 {path} 的权限目录标记必须包含路由与权限两个参数")
}

pub(crate) fn route_permission_method_missing(path: &str) -> String {
    format!("路由 {path} 的权限未绑定到 HTTP 方法")
}

pub(crate) fn route_method_handler_not_path(path: &str, method: &str) -> String {
    format!("路由 {path} 的 {method} 处理器必须是函数路径")
}
