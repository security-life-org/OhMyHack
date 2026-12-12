use std::{fs, process::Command};

#[test]
fn live_attachments_are_checked_before_network_access() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config, "[security]\nallow_provider_requests = true\n[providers.local]\nkind = 'openai_compatible'\nbase_url = 'http://127.0.0.1:1/v1'\ndefault_model = 'fixture'\n").unwrap();
    fs::write(dir.path().join(".env"), "fixture").unwrap();
    fs::write(dir.path().join("large.txt"), "x".repeat(8193)).unwrap();
    for (path, expected) in [
        ("../outside", "workspace-relative path"),
        (".env", "attachment denied by policy"),
        ("large.txt", "attachment exceeds 8 KiB"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ohmyhack"))
            .arg("--config")
            .arg(&config)
            .arg("--workspace")
            .arg(dir.path())
            .args([
                "--json",
                "run",
                "--live",
                "--approve-files",
                "--provider",
                "local",
                "--file",
                path,
                "Summarize",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(json["error"].as_str().unwrap().contains(expected), "{json}");
    }
}
