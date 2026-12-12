use std::{fs, path::Path, process::Command};

fn run(workspace: &Path, args: &[&str]) -> std::process::Output {
    let config = workspace.join("config.toml");
    if !config.exists() {
        fs::write(&config, "").unwrap();
    }
    Command::new(env!("CARGO_BIN_EXE_ohmyhack"))
        .arg("--config")
        .arg(&config)
        .arg("--workspace")
        .arg(workspace)
        .args(args)
        .output()
        .unwrap()
}

fn init(workspace: &Path) -> std::process::Output {
    run(
        workspace,
        &[
            "--json",
            "engagement",
            "init",
            "--id",
            "lab-a",
            "--name",
            "Lab A",
            "--authorization-ref",
            "LAB-2026-01",
            "--operator",
            "sudo3rs",
            "--not-before",
            "2026-01-01T00:00:00Z",
            "--not-after",
            "2026-12-31T23:59:59Z",
            "--data-handling",
            "Keep evidence in the lab volume.",
            "--stop-criteria",
            "Stop on unexpected production traffic.",
            "--emergency-contact",
            "lab@example.com",
            "--target",
            "domain:lab.example.com",
            "--target",
            "cidr:10.10.0.0/24",
            "--exclude",
            "domain:prod.example.com",
            "--allow",
            "observe",
            "--allow",
            "validate",
        ],
    )
}

#[test]
fn engagement_lifecycle_is_offline_until_accepted() {
    let directory = tempfile::tempdir().unwrap();
    let output = init(directory.path());
    assert!(output.status.success(), "{output:?}");
    let created: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(created["accepted"], false);
    assert_eq!(created["engagement"]["targets"], 2);

    let list = run(directory.path(), &["--json", "engagement", "list"]);
    assert!(list.status.success(), "{list:?}");
    let list: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(list["engagements"][0]["id"], "lab-a");
    assert_eq!(list["engagements"][0]["accepted"], false);

    let show = run(directory.path(), &["--json", "engagement", "show", "lab-a"]);
    assert!(show.status.success(), "{show:?}");
    let show: serde_json::Value = serde_json::from_slice(&show.stdout).unwrap();
    assert_eq!(show["accepted"], false);
    assert_eq!(show["acceptance_valid"], false);
    assert_eq!(show["statement_hash"].as_str().unwrap().len(), 64);
    assert!(
        show["statement"]
            .as_str()
            .unwrap()
            .contains("cidr:10.10.0.0/24")
    );

    let check = run(
        directory.path(),
        &[
            "--json",
            "engagement",
            "check",
            "lab-a",
            "--kind",
            "observe",
            "--target",
            "https://lab.example.com",
        ],
    );
    assert_eq!(check.status.code(), Some(4), "{check:?}");
    let check: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert!(
        check["error"].as_str().unwrap().contains("is not accepted"),
        "{check:?}"
    );

    let log = run(
        directory.path(),
        &["--json", "engagement", "log", "--verify"],
    );
    assert!(log.status.success(), "{log:?}");
    let log: serde_json::Value = serde_json::from_slice(&log.stdout).unwrap();
    assert_eq!(log["valid"], true);
    assert!(log["entries"].as_u64().unwrap() >= 2);
    assert!(
        log["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["event"] == "action.denied")
    );
}

#[test]
fn engagement_init_validates_scope_and_window() {
    let directory = tempfile::tempdir().unwrap();
    let missing_target = run(
        directory.path(),
        &[
            "engagement",
            "init",
            "--id",
            "lab-a",
            "--name",
            "Lab A",
            "--authorization-ref",
            "LAB-1",
            "--operator",
            "operator",
            "--not-before",
            "2026-01-01T00:00:00Z",
            "--not-after",
            "2026-12-31T23:59:59Z",
            "--data-handling",
            "Lab only.",
            "--stop-criteria",
            "Stop on impact.",
            "--emergency-contact",
            "lab@example.com",
        ],
    );
    assert_eq!(missing_target.status.code(), Some(2), "{missing_target:?}");

    let forged = run(
        directory.path(),
        &[
            "engagement",
            "init",
            "--id",
            "lab-b",
            "--name",
            "Lab B",
            "--authorization-ref",
            "LAB-2",
            "--operator",
            "operator",
            "--not-before",
            "2026-12-31T00:00:00Z",
            "--not-after",
            "2026-01-01T00:00:00Z",
            "--data-handling",
            "Lab only.",
            "--stop-criteria",
            "Stop on impact.",
            "--emergency-contact",
            "lab@example.com",
            "--target",
            "*.example.com",
        ],
    );
    assert_eq!(forged.status.code(), Some(2), "{forged:?}");
}

#[test]
fn acceptance_and_approval_cannot_be_scripted() {
    let directory = tempfile::tempdir().unwrap();
    assert!(init(directory.path()).status.success());
    for args in [
        vec!["engagement", "accept", "lab-a"],
        vec![
            "engagement",
            "approve",
            "lab-a",
            "--kind",
            "validate",
            "--target",
            "https://lab.example.com",
        ],
    ] {
        let output = run(directory.path(), &args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains("interactive terminal"), "{error}");
    }
}

#[test]
fn tampered_ledger_is_rejected_by_the_cli() {
    let directory = tempfile::tempdir().unwrap();
    assert!(init(directory.path()).status.success());
    let ledger = directory
        .path()
        .join(".ohmyhack")
        .join("audit")
        .join("ledger.jsonl");
    let text = fs::read_to_string(&ledger).unwrap();
    fs::write(&ledger, text.replace("LAB-2026-01", "LAB-2026-02")).unwrap();
    let output = run(
        directory.path(),
        &["--json", "engagement", "log", "--verify"],
    );
    assert_eq!(output.status.code(), Some(4), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        value["error"]
            .as_str()
            .unwrap()
            .contains("audit ledger is invalid"),
        "{value:?}"
    );
}

#[cfg(unix)]
#[test]
fn state_files_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    assert!(init(directory.path()).status.success());
    let state = directory.path().join(".ohmyhack");
    let file = state.join("engagements").join("lab-a.toml");
    assert_eq!(
        fs::metadata(state.join("engagements"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
}
