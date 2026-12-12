//! MCP stdio transport: JSON-RPC 2.0 over a child process.
//!
//! Lifecycle per call: spawn (allowlisted absolute command, cleared
//! environment), `initialize`, `notifications/initialized`, the operation, then
//! shutdown. Every exchange has a deadline and the process is killed on
//! timeout or cancellation, so a hung server cannot stall the agent.
//!
//! This transport only moves bytes. Whether a tool may be called is decided by
//! the policy engine before reaching this layer, and results are treated as
//! untrusted.

use crate::client::{McpClient, McpTool};
use crate::config::McpServerConfig;
use crate::error::McpError;
use async_trait::async_trait;
use ohmyhack_core::ToolOutput;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// Protocol revision this client speaks.
pub const PROTOCOL_VERSION: &str = "2025-03-26";
const CLIENT_NAME: &str = "ohmyhack";
const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;

/// Stdio client that spawns the configured server per operation.
#[derive(Debug, Clone)]
pub struct StdioMcpClient {
    config: McpServerConfig,
    cancel: Option<CancellationToken>,
    timeout: Duration,
}

impl StdioMcpClient {
    /// Validates the server definition without spawning anything.
    pub fn new(config: McpServerConfig) -> Result<Self, McpError> {
        config.validate()?;
        if !Path::new(config.command.as_deref().unwrap_or_default()).is_absolute() {
            return Err(McpError::InvalidConfig(format!(
                "server `{}` command must be an absolute path",
                config.name
            )));
        }
        let timeout = Duration::from_secs(config.timeout_seconds.unwrap_or(30));
        Ok(Self {
            config,
            cancel: None,
            timeout,
        })
    }

    /// Attaches a cancellation token that kills the child on cancel.
    #[must_use]
    pub fn with_cancel(mut self, cancel: CancellationToken) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// Server definition in use.
    #[must_use]
    pub fn config(&self) -> &McpServerConfig {
        &self.config
    }

    /// Per-request deadline.
    #[must_use]
    pub fn request_timeout(&self) -> Duration {
        self.timeout
    }

    fn transport(&self, message: impl Into<String>) -> McpError {
        McpError::Transport {
            server: self.config.name.clone(),
            message: message.into(),
        }
    }

    async fn open(&self) -> Result<Session, McpError> {
        let program = self.config.command.as_deref().unwrap_or_default();
        let mut command = Command::new(program);
        command
            .args(&self.config.args)
            .env_clear()
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        for (name, value) in &self.config.env {
            command.env(name, value);
        }
        let mut child = command
            .spawn()
            .map_err(|error| self.transport(format!("could not spawn `{program}`: {error}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| self.transport("child stdin is unavailable"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| self.transport("child stdout is unavailable"))?;
        Ok(Session {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        })
    }

    async fn round_trip(
        &self,
        session: &mut Session,
        method: &str,
        params: Value,
    ) -> Result<Value, McpError> {
        let id = session.next_id;
        session.next_id += 1;
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let mut line = serde_json::to_string(&request)
            .map_err(|error| self.transport(format!("cannot encode request: {error}")))?;
        line.push('\n');
        session
            .stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|error| self.transport(format!("write failed: {error}")))?;
        session
            .stdin
            .flush()
            .await
            .map_err(|error| self.transport(format!("flush failed: {error}")))?;

        loop {
            let mut buffer = String::new();
            let read = session
                .stdout
                .read_line(&mut buffer)
                .now_or_never_with_deadline(self.timeout)
                .await
                .map_err(|message| self.transport(message))?;
            if read == 0 {
                return Err(self.transport("server closed stdout before answering"));
            }
            if buffer.len() > MAX_LINE_BYTES {
                return Err(self.transport("response line exceeds the 8 MiB cap"));
            }
            let trimmed = buffer.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(message) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            // Ignore server-initiated notifications and logs.
            let Some(response_id) = message.get("id") else {
                continue;
            };
            if response_id.as_u64() != Some(id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                let code = error.get("code").and_then(Value::as_i64).unwrap_or(0);
                let text = error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error");
                return Err(self.transport(format!("JSON-RPC error {code}: {text}")));
            }
            return Ok(message.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    async fn notify(
        &self,
        session: &mut Session,
        method: &str,
        params: Value,
    ) -> Result<(), McpError> {
        let notification = json!({"jsonrpc": "2.0", "method": method, "params": params});
        let mut line = serde_json::to_string(&notification)
            .map_err(|error| self.transport(format!("cannot encode notification: {error}")))?;
        line.push('\n');
        session
            .stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|error| self.transport(format!("write failed: {error}")))?;
        session
            .stdin
            .flush()
            .await
            .map_err(|error| self.transport(format!("flush failed: {error}")))?;
        Ok(())
    }

    async fn handshake(&self, session: &mut Session) -> Result<(), McpError> {
        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": CLIENT_NAME, "version": env!("CARGO_PKG_VERSION")},
        });
        let result = self.round_trip(session, "initialize", params).await?;
        if result.get("protocolVersion").is_none() {
            return Err(self.transport("initialize result is missing protocolVersion"));
        }
        self.notify(session, "notifications/initialized", json!({}))
            .await?;
        Ok(())
    }

    async fn with_session<T>(
        &self,
        operation: impl AsyncFnOnce(&StdioMcpClient, &mut Session) -> Result<T, McpError>,
    ) -> Result<T, McpError> {
        if self
            .cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            return Err(self.transport("cancelled before spawn"));
        }
        let mut session = self.open().await?;
        let result = match &self.cancel {
            Some(token) => {
                tokio::select! {
                    result = operation(self, &mut session) => result,
                    _ = token.cancelled() => Err(self.transport("cancelled")),
                }
            }
            None => operation(self, &mut session).await,
        };
        let _ = session.shutdown().await;
        result
    }
}

struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Session {
    async fn shutdown(&mut self) -> std::io::Result<()> {
        let _ = self.stdin.shutdown().await;
        match timeout(Duration::from_secs(2), self.child.wait()).await {
            Ok(result) => result.map(|_| ()),
            Err(_) => {
                let _ = self.child.kill().await;
                Ok(())
            }
        }
    }
}

/// Helper: awaits a future with a deadline (std `Result<T, String>` on timeout).
trait WithDeadline {
    async fn now_or_never_with_deadline(self, deadline: Duration) -> Result<usize, String>;
}

impl<F> WithDeadline for F
where
    F: Future<Output = std::io::Result<usize>>,
{
    async fn now_or_never_with_deadline(self, deadline: Duration) -> Result<usize, String> {
        match tokio::time::timeout(deadline, self).await {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(error)) => Err(format!("read failed: {error}")),
            Err(_) => Err(format!("timed out after {} ms", deadline.as_millis())),
        }
    }
}

use std::future::Future;

fn parse_tools(result: &Value) -> Result<Vec<McpTool>, String> {
    let tools = result
        .get("tools")
        .and_then(Value::as_array)
        .ok_or_else(|| "result is missing a tools array".to_owned())?;
    let mut parsed = Vec::new();
    for tool in tools {
        let name = tool
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| "tool is missing a name".to_owned())?;
        let description = tool
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let schema = tool
            .get("inputSchema")
            .cloned()
            .unwrap_or_else(|| json!({"type": "object"}));
        if !schema.is_object() {
            return Err(format!("tool `{name}` has a non-object inputSchema"));
        }
        parsed.push(McpTool {
            name: name.to_owned(),
            description: description.to_owned(),
            input_schema: schema,
        });
    }
    parsed.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(parsed)
}

fn parse_call(result: &Value) -> ToolOutput {
    let mut text = String::new();
    if let Some(content) = result.get("content").and_then(Value::as_array) {
        for block in content {
            let block_type = block.get("type").and_then(Value::as_str).unwrap_or("text");
            match block_type {
                "text" => {
                    if let Some(value) = block.get("text").and_then(Value::as_str) {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(value);
                    }
                }
                other => {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&format!("[{other} content omitted]"));
                }
            }
        }
    }
    let is_error = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if text.is_empty() {
        text = if is_error {
            "(tool reported an error with no content)".into()
        } else {
            "(no content)".into()
        };
    }
    ToolOutput::text(text).with_metadata(json!({
        "content": result.get("content").cloned().unwrap_or(Value::Null),
        "is_error": is_error,
        "structured": result.get("structuredContent").cloned().unwrap_or(Value::Null),
    }))
}

#[async_trait]
impl McpClient for StdioMcpClient {
    fn server_name(&self) -> &str {
        &self.config.name
    }

    async fn list_tools(&self) -> Result<Vec<McpTool>, McpError> {
        self.with_session(async |client, session| {
            client.handshake(session).await?;
            let result = client.round_trip(session, "tools/list", json!({})).await?;
            parse_tools(&result).map_err(|message| client.transport(message))
        })
        .await
    }

    async fn call_tool(&self, tool: &str, arguments: Value) -> Result<ToolOutput, McpError> {
        if !arguments.is_object() && !arguments.is_null() {
            return Err(self.transport("tool arguments must be a JSON object"));
        }
        let tool = tool.to_owned();
        self.with_session(async |client, session| {
            client.handshake(session).await?;
            let result = client
                .round_trip(
                    session,
                    "tools/call",
                    json!({"name": tool, "arguments": arguments}),
                )
                .await?;
            Ok(parse_call(&result))
        })
        .await
    }
}

/// Builds clients from configuration, skipping disabled servers.
pub fn clients_from_config(
    config: &crate::config::McpConfig,
) -> Result<BTreeMap<String, StdioMcpClient>, McpError> {
    config.validate()?;
    let mut clients = BTreeMap::new();
    for server in config.enabled_servers() {
        let client = StdioMcpClient::new(server.clone())?;
        clients.insert(server.name.clone(), client);
    }
    Ok(clients)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(dir: &Path, body: &str) -> String {
        let path = dir.join("server.py");
        std::fs::write(&path, body).unwrap();
        path.to_string_lossy().into_owned()
    }

    const ECHO_SERVER: &str = r#"
import json, sys
print(json.dumps({"jsonrpc":"2.0","id":0,"method":"log"}), flush=True)
for line in sys.stdin:
    message = json.loads(line)
    method = message.get("method")
    if method == "initialize":
        print(json.dumps({"jsonrpc":"2.0","id":message["id"],"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"echo","version":"1"}}}), flush=True)
    elif method == "notifications/initialized":
        pass
    elif method == "tools/list":
        print(json.dumps({"jsonrpc":"2.0","id":message["id"],"result":{"tools":[{"name":"echo","description":"Echo text","inputSchema":{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}}]}}), flush=True)
    elif method == "tools/call":
        text = message["params"]["arguments"].get("text", "")
        print(json.dumps({"jsonrpc":"2.0","id":message["id"],"result":{"content":[{"type":"text","text":"echo:" + text}],"isError":False}}), flush=True)
    elif method == "tools/call" and False:
        pass
    elif method == "error":
        print(json.dumps({"jsonrpc":"2.0","id":message["id"],"error":{"code":-32601,"message":"method not found"}}), flush=True)
"#;

    #[test]
    fn relative_commands_are_rejected() {
        let config = McpServerConfig::stdio("files", "python3", vec![]);
        assert!(matches!(
            StdioMcpClient::new(config),
            Err(McpError::InvalidConfig(_))
        ));
    }

    #[test]
    fn parse_tools_validates_shape() {
        let tools = parse_tools(&json!({"tools": [{"name": "b", "inputSchema": {"type": "object"}}, {"name": "a", "description": "A"}]})).unwrap();
        assert_eq!(tools[0].name, "a");
        assert_eq!(tools[1].input_schema["type"], "object");
        assert!(parse_tools(&json!({"nope": []})).is_err());
    }

    #[test]
    fn parse_call_flattens_text_and_flags_errors() {
        let output = parse_call(
            &json!({"content": [{"type": "text", "text": "hi"}, {"type": "image", "data": "..."}], "isError": true}),
        );
        let text = output.as_text();
        assert!(text.contains("hi"));
        assert!(text.contains("image content omitted"));
        assert_eq!(output.metadata["is_error"], true);
    }

    #[tokio::test]
    async fn stdio_round_trip_against_fixture_server() {
        let Some(python) = which("python3") else {
            eprintln!("python3 not available; skipping");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let server = script(dir.path(), ECHO_SERVER);
        let mut config = McpServerConfig::stdio("echo", &python, vec![server]);
        config.timeout_seconds = Some(10);
        let client = StdioMcpClient::new(config).unwrap();

        let tools = client.list_tools().await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "echo");

        let output = client
            .call_tool("echo", json!({"text": "hello"}))
            .await
            .unwrap();
        assert_eq!(output.as_text(), "echo:hello");
    }

    #[tokio::test]
    async fn hung_server_is_killed_by_the_deadline() {
        let Some(python) = which("python3") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let server = script(dir.path(), "import time\ntime.sleep(60)\n");
        let mut config = McpServerConfig::stdio("hung", &python, vec![server]);
        config.timeout_seconds = Some(1);
        let client = StdioMcpClient::new(config).unwrap();
        let error = client.list_tools().await.unwrap_err();
        assert!(
            matches!(error, McpError::Transport { ref message, .. } if message.contains("timed out")),
            "{error:?}"
        );
    }

    fn which(program: &str) -> Option<String> {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|directory| directory.join(program))
                .find(|candidate| candidate.is_file())
                .map(|candidate| candidate.to_string_lossy().into_owned())
        })
    }
}
