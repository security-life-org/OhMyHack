use std::{fs, process::Command};

#[test]
fn search_lists_matching_paths_but_excludes_ignored_and_sensitive_files() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config, "").unwrap();
    fs::write(dir.path().join(".gitignore"), "auth-ignored.rs\n").unwrap();
    for path in ["Auth.rs", "auth-ignored.rs", "auth.pem", "other.rs"] {
        fs::write(dir.path().join(path), "fixture").unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_ohmyhack"))
        .arg("--config")
        .arg(config)
        .arg("--workspace")
        .arg(dir.path())
        .args(["--json", "search", "auth"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"paths": ["Auth.rs"], "truncated": false})
    );
}
