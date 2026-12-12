//! Restricted process execution.
//!
//! Guarantees for every spawn:
//! - executable must be an absolute existing file,
//! - arguments are passed as an array (no shell interpolation),
//! - working directory is contained by the workspace boundary,
//! - environment is cleared and rebuilt from an allowlist,
//! - wall-clock timeout, output caps, and cancellation are enforced.
//!
//! This is **restricted execution**, not full sandbox isolation. The child can
//! still access anything the current user can. Landlock/seccomp are Phase 3.

use crate::boundary::WorkspaceBoundary;
use crate::environment::EnvPolicy;
use crate::error::ProcessError;
use crate::output::text_from_bytes;
use crate::timeout::bounded_timeout;
use ohmyhack_core::config::ExecutionConfig;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// A fully explicit process invocation.
#[derive(Debug, Clone)]
pub struct ProcessSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Workspace-relative (or workspace-absolute) working directory.
    pub cwd: Option<PathBuf>,
    pub env: BTreeMap<String, String>,
    pub timeout: Duration,
    /// Zero means "use the executor default".
    pub max_output_bytes: usize,
    pub cancel: Option<CancellationToken>,
}

impl ProcessSpec {
    /// Builds a spec for an executable.
    #[must_use]
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: BTreeMap::new(),
            timeout: Duration::from_secs(120),
            max_output_bytes: 0,
            cancel: None,
        }
    }

    /// Adds arguments.
    #[must_use]
    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the working directory (must stay inside the workspace).
    #[must_use]
    pub fn with_cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    /// Adds environment variables; each must be allowlisted.
    #[must_use]
    pub fn with_env(mut self, env: BTreeMap<String, String>) -> Self {
        self.env = env;
        self
    }

    /// Sets the timeout.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Sets the output cap (zero keeps the executor default).
    #[must_use]
    pub fn with_max_output_bytes(mut self, bytes: usize) -> Self {
        self.max_output_bytes = bytes;
        self
    }

    /// Attaches a cancellation token.
    #[must_use]
    pub fn with_cancel(mut self, token: CancellationToken) -> Self {
        self.cancel = Some(token);
        self
    }
}

/// Captured process result.
#[derive(Debug, Clone)]
pub struct ProcessOutput {
    pub program: PathBuf,
    pub status: ExitStatus,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub duration_ms: u64,
}

impl ProcessOutput {
    /// Whether the process exited successfully.
    #[must_use]
    pub fn success(&self) -> bool {
        self.status.success()
    }
}

/// Executor for explicit, bounded child processes.
#[derive(Debug, Clone)]
pub struct ProcessExecutor {
    boundary: WorkspaceBoundary,
    env_policy: EnvPolicy,
    default_timeout: Duration,
    max_timeout: Duration,
    max_output_bytes: usize,
}

impl ProcessExecutor {
    /// Builds an executor with explicit limits.
    #[must_use]
    pub fn new(
        boundary: WorkspaceBoundary,
        env_policy: EnvPolicy,
        default_timeout: Duration,
        max_timeout: Duration,
        max_output_bytes: usize,
    ) -> Self {
        Self {
            boundary,
            env_policy,
            default_timeout,
            max_timeout,
            max_output_bytes: max_output_bytes.max(1),
        }
    }

    /// Builds an executor from configuration defaults.
    #[must_use]
    pub fn with_defaults(boundary: WorkspaceBoundary, config: &ExecutionConfig) -> Self {
        Self::new(
            boundary,
            EnvPolicy::default(),
            Duration::from_secs(config.default_timeout.max(1)),
            Duration::from_secs(3_600),
            config.max_output_bytes,
        )
    }

    /// Workspace boundary in use.
    #[must_use]
    pub fn boundary(&self) -> &WorkspaceBoundary {
        &self.boundary
    }

    /// Executes a process and waits for it under the configured limits.
    pub async fn execute(&self, spec: &ProcessSpec) -> Result<ProcessOutput, ProcessError> {
        self.validate_program(&spec.program)?;
        let cwd = self.resolve_cwd(spec.cwd.as_deref())?;
        let requested_env = self.env_policy.requested(&spec.env)?;
        let mut environment = self.env_policy.base_environment();
        environment.extend(requested_env);

        let timeout = bounded_timeout(Some(spec.timeout), self.default_timeout, self.max_timeout);
        let output_limit = if spec.max_output_bytes == 0 {
            self.max_output_bytes
        } else {
            spec.max_output_bytes.min(self.max_output_bytes)
        };

        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .current_dir(&cwd)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in &environment {
            command.env(name, value);
        }
        #[cfg(unix)]
        command.process_group(0);

        let started = Instant::now();
        let mut child = command.spawn().map_err(|source| ProcessError::Spawn {
            program: spec.program.clone(),
            source,
        })?;

        let stdout_task = child
            .stdout
            .take()
            .map(|stdout| tokio::spawn(read_capped(stdout, output_limit)));
        let stderr_task = child
            .stderr
            .take()
            .map(|stderr| tokio::spawn(read_capped(stderr, output_limit)));

        enum WaitOutcome {
            Exited(std::io::Result<ExitStatus>),
            TimedOut,
            Cancelled,
        }

        let cancel = spec.cancel.clone();
        let outcome = tokio::select! {
            result = tokio::time::timeout(timeout, child.wait()) => match result {
                Ok(status) => WaitOutcome::Exited(status),
                Err(_) => WaitOutcome::TimedOut,
            },
            _ = wait_for_cancel(cancel.as_ref()) => WaitOutcome::Cancelled,
        };

        let status = match outcome {
            WaitOutcome::Exited(Ok(status)) => status,
            WaitOutcome::Exited(Err(source)) => {
                return Err(ProcessError::Wait {
                    program: spec.program.clone(),
                    source,
                });
            }
            WaitOutcome::TimedOut => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(ProcessError::Timeout {
                    program: spec.program.clone(),
                    millis: timeout.as_millis(),
                });
            }
            WaitOutcome::Cancelled => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(ProcessError::Cancelled(spec.program.clone()));
            }
        };

        let (stdout, stdout_truncated) = collect(stdout_task).await?;
        let (stderr, stderr_truncated) = collect(stderr_task).await?;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        Ok(ProcessOutput {
            program: spec.program.clone(),
            exit_code: status.code(),
            status,
            stdout,
            stderr,
            stdout_truncated,
            stderr_truncated,
            duration_ms,
        })
    }

    fn validate_program(&self, program: &Path) -> Result<(), ProcessError> {
        if !program.is_absolute() {
            return Err(ProcessError::NotAbsolute(program.to_path_buf()));
        }
        if !program.exists() {
            return Err(ProcessError::ProgramMissing(program.to_path_buf()));
        }
        if !program.is_file() {
            return Err(ProcessError::ProgramNotFile(program.to_path_buf()));
        }
        Ok(())
    }

    fn resolve_cwd(&self, cwd: Option<&Path>) -> Result<PathBuf, ProcessError> {
        let Some(cwd) = cwd else {
            return Ok(self.boundary.root().to_path_buf());
        };
        let relative = if cwd.is_absolute() {
            cwd.strip_prefix(self.boundary.root())
                .map_err(|_| ProcessError::InvalidWorkingDirectory(cwd.to_path_buf()))?
                .to_path_buf()
        } else {
            cwd.to_path_buf()
        };
        let resolved = self
            .boundary
            .resolve_existing(&relative)
            .map_err(|_| ProcessError::InvalidWorkingDirectory(cwd.to_path_buf()))?;
        if !resolved.is_dir() {
            return Err(ProcessError::InvalidWorkingDirectory(cwd.to_path_buf()));
        }
        Ok(resolved)
    }
}

async fn wait_for_cancel(token: Option<&CancellationToken>) {
    match token {
        Some(token) => token.cancelled().await,
        None => std::future::pending::<()>().await,
    }
}

async fn read_capped<R>(reader: R, limit: usize) -> std::io::Result<(Vec<u8>, bool)>
where
    R: AsyncRead + Unpin,
{
    let mut buffer = Vec::new();
    let cap = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    reader.take(cap).read_to_end(&mut buffer).await?;
    let truncated = buffer.len() > limit;
    if truncated {
        buffer.truncate(limit);
    }
    Ok((buffer, truncated))
}

async fn collect(
    handle: Option<JoinHandle<std::io::Result<(Vec<u8>, bool)>>>,
) -> Result<(String, bool), ProcessError> {
    let Some(handle) = handle else {
        return Ok((String::new(), false));
    };
    let result = handle
        .await
        .map_err(|error| ProcessError::Output(error.to_string()))?
        .map_err(|error| ProcessError::Output(error.to_string()))?;
    let (bytes, bytes_truncated) = result;
    let (text, text_truncated) = text_from_bytes(&bytes, bytes.len());
    Ok((text, bytes_truncated || text_truncated))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn executor() -> (tempfile::TempDir, ProcessExecutor) {
        let dir = tempdir().unwrap();
        let boundary = WorkspaceBoundary::new(dir.path()).unwrap();
        let executor = ProcessExecutor::new(
            boundary,
            EnvPolicy::default(),
            Duration::from_secs(5),
            Duration::from_secs(10),
            1024,
        );
        (dir, executor)
    }

    #[tokio::test]
    async fn captures_stdout_and_exit_code() {
        let (_dir, executor) = executor();
        let output = executor
            .execute(&ProcessSpec::new("/bin/sh").with_args(["-c", "printf hello"]))
            .await
            .unwrap();
        assert!(output.success());
        assert_eq!(output.exit_code, Some(0));
        assert_eq!(output.stdout, "hello");
    }

    #[tokio::test]
    async fn captures_nonzero_exit() {
        let (_dir, executor) = executor();
        let output = executor
            .execute(&ProcessSpec::new("/bin/sh").with_args(["-c", "exit 7"]))
            .await
            .unwrap();
        assert!(!output.success());
        assert_eq!(output.exit_code, Some(7));
    }

    #[tokio::test]
    async fn enforces_timeout() {
        let (_dir, executor) = executor();
        let error = executor
            .execute(
                &ProcessSpec::new("/bin/sh")
                    .with_args(["-c", "sleep 5"])
                    .with_timeout(Duration::from_millis(100)),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, ProcessError::Timeout { .. }));
    }

    #[tokio::test]
    async fn enforces_output_limit() {
        let (_dir, executor) = executor();
        let output = executor
            .execute(
                &ProcessSpec::new("/bin/sh")
                    .with_args(["-c", "printf 'abcdefghijklmnopqrstuvwxyz'"])
                    .with_max_output_bytes(8),
            )
            .await
            .unwrap();
        assert_eq!(output.stdout.len(), 8);
        assert!(output.stdout_truncated);
    }

    #[tokio::test]
    async fn rejects_non_allowlisted_environment() {
        let (_dir, executor) = executor();
        let mut env = BTreeMap::new();
        env.insert("OHMYHACK_TEST_SECRET".to_owned(), "value".to_owned());
        let error = executor
            .execute(&ProcessSpec::new("/bin/true").with_env(env))
            .await
            .unwrap_err();
        assert!(
            matches!(error, ProcessError::EnvNotAllowed(name) if name == "OHMYHACK_TEST_SECRET")
        );
    }

    #[tokio::test]
    async fn rejects_relative_program() {
        let (_dir, executor) = executor();
        let error = executor.execute(&ProcessSpec::new("sh")).await.unwrap_err();
        assert!(matches!(error, ProcessError::NotAbsolute(_)));
    }

    #[tokio::test]
    async fn rejects_cwd_outside_workspace() {
        let (_dir, executor) = executor();
        let error = executor
            .execute(&ProcessSpec::new("/bin/true").with_cwd("../"))
            .await
            .unwrap_err();
        assert!(matches!(error, ProcessError::InvalidWorkingDirectory(_)));
    }

    #[tokio::test]
    async fn cancellation_kills_the_child() {
        let (_dir, executor) = executor();
        let token = CancellationToken::new();
        let cancel = token.clone();
        let helper = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            cancel.cancel();
        });
        let error = executor
            .execute(
                &ProcessSpec::new("/bin/sh")
                    .with_args(["-c", "sleep 5"])
                    .with_cancel(token),
            )
            .await
            .unwrap_err();
        helper.await.unwrap();
        assert!(matches!(error, ProcessError::Cancelled(_)));
    }
}
