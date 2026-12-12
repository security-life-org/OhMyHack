use std::{fs, io::ErrorKind, net::TcpListener, process::Command};

#[test]
fn preview_shows_selected_file_without_contacting_provider() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config, format!("[security]\nallow_provider_requests = true\n[agent]\nmax_execution_seconds = 1\n[providers.fixture]\nkind = 'openai_compatible'\nbase_url = 'http://{}/v1'\ndefault_model = 'fixture-model'\n", listener.local_addr().unwrap())).unwrap();
    fs::write(dir.path().join("selected.rs"), "selected content").unwrap();
    fs::write(dir.path().join("private.rs"), "unselected content").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ohmyhack"))
        .arg("--config")
        .arg(config)
        .arg("--workspace")
        .arg(dir.path())
        .args([
            "--json",
            "run",
            "--live",
            "--preview",
            "--provider",
            "fixture",
            "--file",
            "selected.rs",
            "Review this file",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["sent"], false);
    assert_eq!(result["provider"], "fixture");
    assert_eq!(result["model"], "fixture-model");
    let prompt = result["prompt"].as_str().unwrap();
    assert!(prompt.contains("selected.rs") && prompt.contains("selected content"));
    assert!(!prompt.contains("unselected content"));
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}
