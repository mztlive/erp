#![allow(dead_code, unused_imports)]
//! 为 HTTP handler crate 生成与路由扫描一致的策略权限白名单。
//! 路由仍在 erp-server，但 handler 比 erp-server 更早编译，因此白名单在本 crate 的 OUT_DIR 生成。
use std::path::{Path, PathBuf};
use std::{env, fs, io};

#[path = "../erp-server/build_catalog.rs"]
mod build_catalog;
#[path = "../erp-server/build_errors.rs"]
mod build_errors;
#[path = "../erp-server/build_format.rs"]
mod build_format;
#[path = "../erp-server/build_permissions.rs"]
mod build_permissions;
#[path = "../erp-server/build_policy_catalog.rs"]
mod build_policy_catalog;
#[path = "../erp-server/build_route_overrides.rs"]
mod build_route_overrides;
#[path = "../erp-server/route_descriptions.rs"]
mod route_descriptions;

fn main() {
    let server = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../erp-server")
        .canonicalize()
        .expect("erp-server manifest");
    rerun_if_changed(&server.join("src/http/routes"));
    rerun_if_changed(&server.join("build_catalog.rs"));
    rerun_if_changed(&server.join("build_permissions.rs"));
    rerun_if_changed(&server.join("build_policy_catalog.rs"));
    rerun_if_changed(&server.join("build_routes.rs"));
    rerun_if_changed(&server.join("build_route_overrides.rs"));
    rerun_if_changed(&server.join("route_descriptions.rs"));
    let source = fs::read_to_string(server.join("src/http/routes/mod.rs")).expect("必须读取路由前缀");
    let prefix = parse_admin_prefix(&source).expect("必须声明管理端路由前缀");
    let route_handlers = build_catalog::collect_routes(&server).expect("权限路由必须完整可解析");
    let groups = build_catalog::groups(&prefix, &route_handlers).expect("路由必须引用有效的显式权限定义");
    build_policy_catalog::write_policy_catalog(&groups).expect("权限目录必须随运行版本生成");
}

pub(crate) fn write_if_changed(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    let content = content.as_ref();
    if let Ok(existing) = fs::read(path)
        && existing == content
    {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

fn rerun_if_changed(path: &Path) {
    if path.exists() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

fn parse_admin_prefix(content: &str) -> Option<String> {
    let marker = "nest(";
    let mut index = 0;
    while let Some(pos) = content[index..].find(marker) {
        let start = index + pos + marker.len();
        let mut cursor = start;
        let bytes = content.as_bytes();
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || bytes[cursor] != b'"' {
            index = start;
            continue;
        }
        cursor += 1;
        let path_start = cursor;
        while cursor < bytes.len() && bytes[cursor] != b'"' {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }
        let path = &content[path_start..cursor];
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || bytes[cursor] != b',' {
            index = cursor;
            continue;
        }
        cursor += 1;
        let expr_start = cursor;
        let mut depth = 1;
        let mut end = cursor;
        while end < bytes.len() {
            match bytes[end] {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                },
                _ => {},
            }
            end += 1;
        }
        if end >= bytes.len() {
            break;
        }
        let expr = &content[expr_start..end];
        if expr.contains("admin::routes") {
            return Some(path.to_string());
        }
        index = end + 1;
    }
    None
}

fn escape_ts(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}
