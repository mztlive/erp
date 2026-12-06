use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cli_validates_registration_before_selecting_pilot_or_case() -> io::Result<()> {
    let root = std::env::temp_dir().join(format!("erp-it-catalog-test-{}", std::process::id()));
    fs::create_dir(&root)?;
    let _scratch = Scratch(root.clone());
    let catalog = root.join("docs/api-integration-cases");
    fs::create_dir_all(&catalog)?;
    fs::create_dir(root.join("backend"))?;
    fs::write(root.join("backend/Cargo.toml"), "")?;
    assert!(Command::new("git").args(["init", "-q"]).current_dir(&root).status()?.success());

    let csv = include_str!("../../../../docs/api-integration-cases/access_control.csv");
    let access_control = catalog.join("access_control.csv");
    fs::write(&access_control, csv)?;
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_erp-it"))
            .args(args)
            .current_dir(&root)
            .env("ERP_IT_STATE_DIR", root.join("ledger"))
            .env_remove("ERP_IT_MONGO_BIN_DIR")
            .env_remove("ERP_IT_MONGO_IMAGE")
            .output()
    };
    let plan = cli(&["plan", "--pilot"])?;
    assert!(plan.status.success(), "{}", String::from_utf8_lossy(&plan.stderr));
    assert!(String::from_utf8_lossy(&plan.stdout).contains("TC_002 new "));

    let row = csv.split_inclusive('\n').find(|row| row.starts_with("TC_001,")).unwrap();
    fs::write(&access_control, csv.replacen(row, "", 1))?;
    let missing = "registered case TC_001 is missing from access_control.csv";
    for args in [&["list", "--pilot"][..], &["run", "--pilot", "--case", "TC_002"]] {
        let result = cli(args)?;
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains(missing), "{result:?}");
    }

    let header = csv.lines().next().unwrap();
    fs::write(catalog.join("sales.csv"), format!("{header}\n{row}"))?;
    let result = cli(&["plan", "--pilot", "--case", "TC_002"])?;
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains(missing), "{result:?}");
    Ok(())
}
