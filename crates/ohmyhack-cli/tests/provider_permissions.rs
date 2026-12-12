use std::{fs, io::ErrorKind, net::TcpListener, process::Command};

#[test]
fn live_provider_is_blocked_by_default_even_with_tool_network_enabled() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config, format!("[security]\nallow_network = true\n[agent]\nmax_execution_seconds = 1\n[providers.fixture]\nkind = 'openai_compatible'\nbase_url = 'http://{}/v1'\ndefault_model = 'fixture'\n", listener.local_addr().unwrap())).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ohmyhack"))
        .arg("--config")
        .arg(config)
        .arg("--workspace")
        .arg(dir.path())
        .args(["--json", "run", "--live", "--provider", "fixture", "hello"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4), "{output:?}");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        json["error"]
            .as_str()
            .unwrap()
            .contains("allow_provider_requests")
    );
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}
