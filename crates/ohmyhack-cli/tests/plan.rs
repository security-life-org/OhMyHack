use std::process::Command;

#[test]
fn assessment_profiles_return_only_advisory_stages() {
    let workspace = tempfile::tempdir().unwrap();
    let config = workspace.path().join("config.toml");
    std::fs::write(&config, "").unwrap();
    for profile in ["code-review", "findings-triage", "red-team-tabletop"] {
        let output = Command::new(env!("CARGO_BIN_EXE_ohmyhack"))
            .arg("--config")
            .arg(&config)
            .arg("--workspace")
            .arg(workspace.path())
            .args(["--json", "plan", profile])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["profile"], profile);
        assert_eq!(value["execution"], "none");
        let stages: Vec<_> = value["stages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|stage| stage["id"].as_str().unwrap())
            .collect();
        assert_eq!(stages, ["scope", "review", "handoff"]);
    }
}
