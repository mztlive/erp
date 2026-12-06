use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;

use erp_it::cases::ALL_REGISTERED;
use erp_it::catalog;
use erp_it::spec::{Check, bind_template, evaluate_check, validate_registry};
use serde_json::json;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn validates_full_repository_catalog_and_pilot_registrations() {
    let repo = erp_it::host::repo_root().expect("locate ERP repo root");
    let cases = catalog::load(&repo.join("docs/api-integration-cases")).expect("parse all 54 CSV files");
    assert_eq!(cases.len(), 3492);

    let registered = validate_registry(&cases, &ALL_REGISTERED).expect("pilot registry matches CSV catalog");
    assert_eq!(registered.len(), 28);
}

#[test]
fn cli_detects_missing_moved_or_drifted_catalog_rows() -> io::Result<()> {
    let root = std::env::temp_dir().join(format!("erp-it-contract-test-{}", std::process::id()));
    fs::create_dir_all(&root)?;
    let _scratch = Scratch(root.clone());

    let catalog_dir = root.join("docs/api-integration-cases");
    fs::create_dir_all(&catalog_dir)?;
    fs::create_dir_all(root.join("backend"))?;
    fs::write(root.join("backend/Cargo.toml"), "")?;

    let csv_source = include_str!("../../../../docs/api-integration-cases/access_control.csv");
    let access_csv = catalog_dir.join("access_control.csv");
    fs::write(&access_csv, csv_source)?;

    let run_cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_erp-it")).args(args).env("ERP_IT_REPO_ROOT", &root).output()
    };

    let ok_list = run_cli(&["list", "--module", "access_control"])?;
    assert!(ok_list.status.success(), "{}", String::from_utf8_lossy(&ok_list.stderr));
    assert!(String::from_utf8_lossy(&ok_list.stdout).contains("catalog=156 registered=28 unimplemented=128"));

    // 1. 删除已注册用例行时立即报错。
    let row = csv_source.split_inclusive('\n').find(|line| line.starts_with("TC_001,")).unwrap();
    fs::write(&access_csv, csv_source.replacen(row, "", 1))?;
    let missing_out = run_cli(&["list"])?;
    assert!(!missing_out.status.success());
    assert!(
        String::from_utf8_lossy(&missing_out.stderr)
            .contains("registered case TC_001 is missing from access_control.csv")
    );

    // 2. 用例被挪到错误模块 CSV 时报错。
    let header = csv_source.lines().next().unwrap();
    fs::write(catalog_dir.join("sales.csv"), format!("{header}\n{row}"))?;
    let moved_out = run_cli(&["list"])?;
    assert!(!moved_out.status.success());
    assert!(
        String::from_utf8_lossy(&moved_out.stderr)
            .contains("registered case TC_001 belongs to sales.csv, expected access_control.csv")
    );
    fs::remove_file(catalog_dir.join("sales.csv"))?;

    // 3. CSV expected_result 改动但未同步审查 Rust 断言时报错。
    let drifted = csv_source.replacen("data.total=0，data.items=[]", "data.total=1，data.items=[]", 1);
    fs::write(&access_csv, drifted)?;
    let drift_out = run_cli(&["list"])?;
    assert!(!drift_out.status.success());
    assert!(String::from_utf8_lossy(&drift_out.stderr).contains("TC_1599 changed expected_result"));

    Ok(())
}

#[test]
fn declarative_template_binding_and_json_pointer_checks_work() {
    let bound =
        bind_template("/admin/person-data-scopes/${managed_account_id}", &[("managed_account_id", "u1")])
            .unwrap();
    assert_eq!(bound, "/admin/person-data-scopes/u1");
    assert!(bind_template("/admin/${unknown_placeholder}", &[]).is_err());

    let payload = json!({
        "success": true,
        "data": {
            "version": 1,
            "organization_version": 1,
            "scope_version": "v1",
            "items": [],
        }
    });
    assert!(evaluate_check(&payload, &Check::Eq("/success", json!(true))).is_ok());
    assert!(evaluate_check(&payload, &Check::IsArray("/data/items")).is_ok());
    assert!(evaluate_check(&payload, &Check::IsU64("/data/version")).is_ok());
    assert!(evaluate_check(&payload, &Check::NonEmptyStr("/data/scope_version")).is_ok());
    assert!(
        evaluate_check(&payload, &Check::PointersEq("/data/organization_version", "/data/version")).is_ok()
    );
    assert!(evaluate_check(&payload, &Check::Eq("/data/version", json!(2))).is_err());
}
