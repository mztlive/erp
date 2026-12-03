//! 显式权限目录与 HTTP 路由的构建期装配和校验。
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use erp_permissions::{MODULES, PermissionDef, PermissionModule};

use crate::build_permissions::{
    DOMAIN_MODULES, PermissionGroup, PermissionItem, RouteHandler, append_policy_permissions,
    management_routes,
};
use crate::{build_errors as errors, build_route_overrides};

#[path = "build_routes.rs"]
mod route_parser;

// 按模块顺序提取真实管理端路由，供权限分组和路由合同复用同一组注册事实。
fn route_dirs(manifest: &Path) -> Vec<std::path::PathBuf> {
    let manifest = manifest.canonicalize().unwrap_or_else(|_| manifest.to_path_buf());
    let backend = manifest
        .parent()
        .and_then(|path| path.parent())
        .unwrap_or(&manifest);
    vec![
        manifest.join("src/http/routes"),
        backend.join("apps/erp-app/src/routes"),
        backend.join("apps/erp-http-approvals/src/routes"),
        backend.join("apps/erp-http-platform/src/routes"),
        backend.join("apps/erp-http-supply/src/routes"),
        backend.join("apps/erp-http-commerce/src/routes"),
        backend.join("apps/erp-http-trade/src/routes"),
    ]
}

pub(crate) fn collect_routes(manifest: &Path) -> Result<Vec<RouteHandler>, String> {
    let dirs = route_dirs(manifest);
    let mut routes = Vec::new();
    for module in std::iter::once("admin").chain(DOMAIN_MODULES.iter().copied()) {
        let Some(path) = dirs.iter().map(|root| root.join(format!("{module}.rs"))).find(|path| path.exists()) else {
            continue;
        };
        println!("cargo:rerun-if-changed={}", path.display());
        let source = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let parsed =
            route_parser::parse_routes(&source).map_err(|error| errors::route_source_error(&path, &error))?;
        routes.extend(management_routes(module, parsed));
    }
    for root in &dirs {
        if root.is_dir() {
            reject_unscanned_modules(root)?;
        }
    }
    build_route_overrides::validate(&routes)?;
    Ok(routes)
}

// 生成前核对管理端挂载是否都在采集清单中；新路由模块未登记时返回错误，避免遗漏权限接口。
fn reject_unscanned_modules(root: &Path) -> Result<(), String> {
    for entry in fs::read_dir(root).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("rs") {
            continue;
        }
        let module =
            path.file_stem().and_then(|name| name.to_str()).ok_or(errors::ROUTE_FILE_NAME_NOT_UTF8)?;
        if module == "admin" || DOMAIN_MODULES.contains(&module) {
            continue;
        }
        let source = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let routes = route_parser::parse_routes(&source)?;
        if routes.iter().any(|route| route.permission.is_some()) {
            return Err(errors::unregistered_protected_route_module(module));
        }
    }
    Ok(())
}

// 校验并索引实际编译的权限定义，供解析路由引用；允许同一权限使用不同展示引用。
pub(crate) fn registry(modules: &[PermissionModule]) -> Result<HashMap<String, PermissionDef>, String> {
    let mut definitions = HashMap::new();
    let mut module_names = HashSet::new();
    let mut groups = HashMap::new();
    for module in modules {
        if !module_names.insert(module.name) {
            return Err(errors::duplicate_permission_module(module.name));
        }
        for (name, definition) in module.entries {
            if definition.description.is_empty()
                || definition.group.name.is_empty()
                || definition.group.description.is_empty()
            {
                return Err(errors::permission_presentation_missing(name));
            }
            if let Some(previous) = groups.insert(definition.group.name, definition.group.description)
                && previous != definition.group.description
            {
                return Err(errors::inconsistent_permission_group(definition.group.name));
            }
            let symbol = format!("{}::{name}", module.name);
            if definitions.insert(symbol.clone(), *definition).is_some() {
                return Err(errors::duplicate_permission_definition(&symbol));
            }
        }
    }
    Ok(definitions)
}

// 用路由引用的显式定义生成前端权限分组，保留原业务顺序和展示差异。
pub(crate) fn groups(
    prefix: &str,
    routes: &[RouteHandler],
) -> Result<Vec<(String, PermissionGroup)>, String> {
    let definitions = registry(MODULES)?;
    project_groups(prefix, routes, &definitions)
}

fn project_groups(
    prefix: &str,
    routes: &[RouteHandler],
    definitions: &HashMap<String, PermissionDef>,
) -> Result<Vec<(String, PermissionGroup)>, String> {
    let mut groups = HashMap::<String, PermissionGroup>::new();
    let mut order = Vec::new();
    for route in routes {
        if exempt(route) {
            continue;
        }
        let definition = resolve(route, definitions)?;
        let name = definition.group.name;
        let entry = groups.entry(name.into()).or_insert_with(|| {
            order.push(name.into());
            PermissionGroup { desc: definition.group.description.into(), permissions: Vec::new() }
        });
        entry.permissions.push(PermissionItem {
            module: "admin".into(),
            method: route.method.clone(),
            path: format!("{}/{}", prefix.trim_end_matches('/'), route.path.trim_start_matches('/')),
            description: definition.description.into(),
            resource: definition.permission.resource().into(),
            action: definition.permission.action().into(),
        });
    }
    append_policy_permissions(&mut groups, &mut order);
    Ok(order
        .into_iter()
        .map(|name| {
            let group = groups.remove(&name).expect("分组顺序只登记已插入的分组");
            (name, group)
        })
        .collect())
}

fn exempt(route: &RouteHandler) -> bool {
    route.permission.is_none()
        && (route.path.starts_with("/public/selection/")
            || route.path.starts_with("/public/sales-selections/")
            || matches!(route.path.as_str(), "/settlement-parties" | "/settlement-parties/selected"))
}

fn resolve(
    route: &RouteHandler,
    definitions: &HashMap<String, PermissionDef>,
) -> Result<PermissionDef, String> {
    for symbol in &route.guards {
        if !definitions.contains_key(symbol) {
            return Err(errors::route_permission_unregistered(&route.method, &route.path, symbol));
        }
    }
    let symbol = route
        .permission
        .as_ref()
        .ok_or_else(|| errors::route_permission_binding_missing(&route.method, &route.path))?;
    let required = definitions
        .get(symbol)
        .ok_or_else(|| errors::route_permission_unregistered(&route.method, &route.path, symbol))?;
    let presentation = build_route_overrides::presentation(&route.method, &route.path);
    let mut catalog = if let Some(permission) = presentation.catalog_permission {
        *definitions
            .values()
            .find(|definition| definition.permission == permission)
            .ok_or_else(|| errors::presentation_permission_unregistered(permission))?
    } else {
        *required
    };
    if let Some(group) = presentation.group {
        catalog.group = group;
    }
    if let Some(description) = presentation.description {
        catalog.description = description;
    }
    Ok(catalog)
}

// 把采集结果写成可比较的路由权限合同，只记录协议事实，不把源码符号改名当成合同变化。
pub(crate) fn route_contract(routes: &[RouteHandler]) -> Result<String, String> {
    let definitions = registry(MODULES)?;
    let mut rows = Vec::new();
    for route in routes {
        if exempt(route) {
            continue;
        }
        let definition = resolve(route, &definitions)?;
        rows.push(serde_json::json!({
            "method": route.method, "path": route.path, "handler": route.handler,
            "code": definition.permission, "group": definition.group.name,
            "guards": route.guards.iter().map(|symbol| definitions.get(symbol).expect("全部权限目录标记已校验").permission).collect::<Vec<_>>(),
            "group_desc": definition.group.description, "description": definition.description,
        }));
    }
    serde_json::to_string_pretty(&rows).map_err(|error| error.to_string())
}

// 为库测试生成对真实 Rust 权限常量的引用，防止生成器的显式符号索引指向错误值。
#[cfg(not(test))]
pub(crate) fn compiled_references() -> Result<String, String> {
    let definitions = registry(MODULES)?;
    let mut names = definitions.keys().collect::<Vec<_>>();
    names.sort();
    let mut output = String::from("const COMPILED_PERMISSIONS: &[(&str, &Permission)] = &[\n");
    for name in names {
        output.push_str(&format!("({name:?}, &permissions::{name}),\n"));
    }
    output.push_str("];\n");
    Ok(output)
}

#[cfg(test)]
mod tests {
    use erp_permissions::{self as permissions, Permission, PermissionGroupDef, groups, purchase_order};

    use super::*;

    const SUBMIT: PermissionDef = PermissionDef {
        permission: &purchase_order::SUBMIT,
        group: groups::PURCHASE_ORDER,
        description: "提交",
    };

    include!(concat!(env!("OUT_DIR"), "/permission_references.rs"));

    #[test]
    fn public_index_resolves_to_the_compiled_permission_constants() {
        let actual = registry(MODULES).unwrap();
        for (symbol, permission) in COMPILED_PERMISSIONS {
            assert_eq!(actual[*symbol].permission, *permission, "{symbol}");
        }
    }

    #[test]
    fn registered_catalog_preserves_all_frozen_route_bindings() {
        let manifest = std::env::var("ERP_PERMISSION_MANIFEST_DIR")
            .unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").into());
        let routes = collect_routes(Path::new(&manifest)).unwrap();
        let actual: serde_json::Value = serde_json::from_str(&route_contract(&routes).unwrap()).unwrap();
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("testdata/permission-routes.json")).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn duplicate_symbols_and_inconsistent_groups_fail() {
        const DUPLICATE: PermissionModule =
            PermissionModule { name: "purchase", entries: &[("SUBMIT", SUBMIT), ("SUBMIT", SUBMIT)] };
        assert!(registry(&[DUPLICATE]).unwrap_err().contains("重复的权限定义"));
        const EMPTY: PermissionModule = PermissionModule { name: "purchase", entries: &[] };
        assert!(registry(&[EMPTY, EMPTY]).unwrap_err().contains("重复的权限模块"));
        const WRONG_GROUP: PermissionDef = PermissionDef {
            group: PermissionGroupDef { name: SUBMIT.group.name, description: "不同说明" },
            ..SUBMIT
        };
        const CONFLICT: PermissionModule =
            PermissionModule { name: "purchase", entries: &[("SUBMIT", SUBMIT), ("OTHER", WRONG_GROUP)] };
        assert!(registry(&[CONFLICT]).unwrap_err().contains("说明不一致"));
    }

    #[test]
    fn missing_bindings_and_unknown_definitions_fail() {
        let mut route = RouteHandler {
            method: "POST".into(),
            path: "/purchase-orders/{id}/submit".into(),
            handler: "handler::submit".into(),
            permission: None,
            guards: vec![],
        };
        let definitions = registry(MODULES).unwrap();
        assert!(
            project_groups("/admin", &[route.clone()], &definitions)
                .unwrap_err()
                .contains("缺少显式权限绑定")
        );
        route.permission = Some("purchase_order::MISSING".into());
        assert!(project_groups("/admin", &[route], &definitions).unwrap_err().contains("未登记"));
    }

    #[test]
    fn reuse_keeps_endpoint_descriptions_and_non_http_policy_permissions() {
        let routes = route_parser::parse_routes(
            r#"fn routes() { Router::new()
            .route("/a", permission_route(post(h::submit), permissions::purchase_order::SUBMIT))
            .route("/b", permission_route(post(h::submit), permissions::purchase_order::SUBMIT)); }"#,
        )
        .unwrap();
        let groups = groups("/admin", &routes).unwrap();
        assert_eq!(groups[0].1.permissions.len(), 2);
        assert_eq!(groups[0].1.desc, groups::PURCHASE_ORDER.description);
        assert_eq!(groups[0].1.permissions[0].module, "admin");
        assert_eq!(groups[0].1.permissions[0].path, "/admin/a");
        assert_eq!(
            groups[0].1.permissions[1].description,
            registry(MODULES).unwrap()["purchase_order::SUBMIT"].description
        );
        assert!(groups.iter().flat_map(|(_, group)| &group.permissions).any(|item| item.method == "POLICY"
            && item.resource == "finance_ledger"
            && item.action == "read"));
    }
}
