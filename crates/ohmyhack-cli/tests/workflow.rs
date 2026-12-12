use std::{fs, io::ErrorKind, net::TcpListener, process::Command};

fn fixture_config(
    directory: &std::path::Path,
    address: std::net::SocketAddr,
) -> std::path::PathBuf {
    let config = directory.join("config.toml");
    fs::write(
        &config,
        format!(
            "[general]\ndefault_provider = 'fixture'\n[providers.fixture]\nkind = 'openai_compatible'\nbase_url = 'http://{address}/v1'\ndefault_model = 'fixture-model'\n"
        ),
    )
    .unwrap();
    config
}

fn run(
    config: &std::path::Path,
    workspace: &std::path::Path,
    args: &[&str],
) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ohmyhack"))
        .arg("--config")
        .arg(config)
        .arg("--workspace")
        .arg(workspace)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn workflow_catalog_lists_every_assessment_profile() {
    let workspace = tempfile::tempdir().unwrap();
    let config = workspace.path().join("config.toml");
    fs::write(&config, "").unwrap();
    let output = run(&config, workspace.path(), &["--json", "workflow", "list"]);
    assert!(output.status.success(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let ids: Vec<_> = value["workflows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|workflow| workflow["id"].as_str().unwrap())
        .collect();
    for expected in [
        "planner",
        "pentest",
        "red-team",
        "exploit-development",
        "code-review",
    ] {
        assert!(ids.contains(&expected), "missing {expected}: {ids:?}");
    }
}

#[test]
fn workflow_show_is_offline_and_includes_the_prompt() {
    let workspace = tempfile::tempdir().unwrap();
    let config = workspace.path().join("config.toml");
    fs::write(&config, "").unwrap();
    let output = run(
        &config,
        workspace.path(),
        &[
            "--json",
            "workflow",
            "show",
            "exploit-development",
            "--objective",
            "Triage the lab crash",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["execution"], "none");
    let prompt = value["prompt"].as_str().unwrap();
    assert!(prompt.contains("Triage the lab crash"));
    assert!(prompt.contains("isolated lab"));
    assert!(prompt.contains("turnkey weaponized exploits"));
}

#[test]
fn pentest_plan_keeps_authorization_first() {
    let workspace = tempfile::tempdir().unwrap();
    let config = workspace.path().join("config.toml");
    fs::write(&config, "").unwrap();
    let output = run(
        &config,
        workspace.path(),
        &["--json", "plan", "pentest", "--objective", "Assess staging"],
    );
    assert!(output.status.success(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["profile"], "pentest");
    assert_eq!(value["execution"], "none");
    assert_eq!(value["objective"], "Assess staging");
    assert_eq!(value["stages"][0]["id"], "scope");
    assert!(
        value["authorization"]
            .as_str()
            .unwrap()
            .contains("Written authorization")
    );
}

#[test]
fn workflow_preview_never_connects() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let config = fixture_config(workspace.path(), listener.local_addr().unwrap());
    let output = run(
        &config,
        workspace.path(),
        &[
            "--json",
            "workflow",
            "run",
            "pentest",
            "--objective",
            "Assess the staging app",
            "--preview",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["sent"], false);
    assert_eq!(value["workflow"], "pentest");
    assert_eq!(value["provider"], "fixture");
    assert!(
        value["prompt"]
            .as_str()
            .unwrap()
            .contains("Assess the staging app")
    );
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}

#[test]
fn workflow_confirm_stays_blocked_without_provider_permission() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let config = fixture_config(workspace.path(), listener.local_addr().unwrap());
    let output = run(
        &config,
        workspace.path(),
        &[
            "--json",
            "workflow",
            "run",
            "pentest",
            "--objective",
            "Assess the staging app",
            "--confirm",
        ],
    );
    assert_eq!(output.status.code(), Some(4), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        value["error"]
            .as_str()
            .unwrap()
            .contains("allow_provider_requests")
    );
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}

#[test]
fn workflow_run_requires_an_explicit_preview_or_confirm() {
    let workspace = tempfile::tempdir().unwrap();
    let config = workspace.path().join("config.toml");
    fs::write(&config, "").unwrap();
    let output = run(
        &config,
        workspace.path(),
        &[
            "workflow",
            "run",
            "pentest",
            "--objective",
            "Assess the staging app",
        ],
    );
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}
