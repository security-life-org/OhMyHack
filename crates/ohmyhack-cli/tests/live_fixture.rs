use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::Command,
    time::Duration,
};

#[test]
fn live_sends_only_selected_workspace_file() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config, format!("[security]\nallow_provider_requests = true\nallow_network = false\n[providers.fixture]\nkind = 'openai_compatible'\nbase_url = 'http://{}/v1'\ndefault_model = 'fixture'\n", listener.local_addr().unwrap())).unwrap();
    fs::write(dir.path().join("selected.txt"), "selected content").unwrap();
    fs::write(dir.path().join("unselected.txt"), "unselected content").unwrap();
    let server = std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let started = std::time::Instant::now();
        let mut socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(err)
                    if err.kind() == std::io::ErrorKind::WouldBlock
                        && started.elapsed() < Duration::from_secs(5) =>
                {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(err) => panic!("fixture connection failed: {err}"),
            }
        };
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("POST /v1/chat/completions "));
        let mut len = None;
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                len = Some(value.trim().parse().unwrap());
            }
        }
        let mut body = vec![0; len.unwrap()];
        reader.read_exact(&mut body).unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let text = body["messages"][0]["content"].as_str().unwrap();
        assert!(text.contains("selected.txt") && text.contains("selected content"));
        assert!(!text.contains("unselected"));
        let reply =
            r#"{"choices":[{"message":{"content":"fixture answer"},"finish_reason":"stop"}]}"#;
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        )
        .unwrap();
    });
    let output = Command::new(env!("CARGO_BIN_EXE_ohmyhack"))
        .arg("--config")
        .arg(config)
        .arg("--workspace")
        .arg(dir.path())
        .args([
            "--json",
            "run",
            "--live",
            "--approve-files",
            "--provider",
            "fixture",
            "--file",
            "selected.txt",
            "Summarize",
        ])
        .output()
        .unwrap();
    server.join().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output["text"], "fixture answer");
}
