//! Configuration model and loader.
//!
//! The config file is TOML, human-editable, and deliberately contains **no
//! secrets**. API keys are referenced by environment-variable name only. This
//! module never stores credentials and validation flags suspicious settings
//! such as auto-approving shell execution.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Default configuration template written by `ohmyhack init`.
pub const DEFAULT_CONFIG_TEMPLATE: &str = r#"# ohmyhack configuration
#
# API keys are NEVER stored in this file. Export them in your shell instead,
# e.g. ANTHROPIC_API_KEY / OPENAI_API_KEY / GEMINI_API_KEY.

[general]
default_provider = "anthropic"
default_model = "claude-sonnet"
interface = "tui"
max_iterations = 30

[agent]
max_tool_calls = 100
max_execution_seconds = 1800
context_budget = 64000

[security]
default_policy = "interactive"
workspace_only = true
allow_network = false
allow_provider_requests = false
allow_external_filesystem = false
require_approval_for_writes = true
require_approval_for_shell = true
require_approval_for_tests = true

[execution]
default_timeout = 120
max_output_bytes = 1048576
max_concurrent_processes = 4

[providers.anthropic]
kind = "anthropic"
enabled = true
base_url = "https://api.anthropic.com"
api_key_env = "ANTHROPIC_API_KEY"
default_model = "claude-sonnet"

[providers.openai]
kind = "openai"
enabled = true
base_url = "https://api.openai.com/v1"
api_key_env = "OPENAI_API_KEY"
default_model = "gpt-5"

[providers.google]
kind = "google"
enabled = true
base_url = "https://generativelanguage.googleapis.com"
api_key_env = "GEMINI_API_KEY"
default_model = "gemini-2.5-pro"

[providers.ollama]
kind = "ollama"
enabled = true
base_url = "http://127.0.0.1:11434"
default_model = "llama3.2"

[storage]
backend = "sqlite"
path = "~/.local/share/ohmyhack/ohmyhack.db"
"#;

/// Top-level configuration document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub general: GeneralConfig,
    pub agent: AgentConfig,
    pub security: SecurityConfig,
    pub execution: ExecutionConfig,
    pub providers: BTreeMap<String, ProviderConfig>,
    pub storage: StorageConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: GeneralConfig::default(),
            agent: AgentConfig::default(),
            security: SecurityConfig::default(),
            execution: ExecutionConfig::default(),
            providers: default_providers(),
            storage: StorageConfig::default(),
        }
    }
}

/// General runtime defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GeneralConfig {
    pub default_provider: String,
    pub default_model: String,
    pub interface: Interface,
    pub max_iterations: u32,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            default_provider: "anthropic".into(),
            default_model: "claude-sonnet".into(),
            interface: Interface::Tui,
            max_iterations: 30,
        }
    }
}

/// Preferred interface when no subcommand is given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interface {
    Cli,
    #[default]
    Tui,
}

/// Agent resource limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentConfig {
    pub max_tool_calls: u32,
    pub max_execution_seconds: u64,
    pub context_budget: usize,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_tool_calls: 100,
            max_execution_seconds: 1800,
            context_budget: 64_000,
        }
    }
}

/// Security policy configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SecurityConfig {
    pub default_policy: PolicyMode,
    pub workspace_only: bool,
    pub allow_network: bool,
    /// Allow CLI and chat to send requests to model providers, including local ones.
    pub allow_provider_requests: bool,
    pub allow_external_filesystem: bool,
    pub require_approval_for_writes: bool,
    pub require_approval_for_shell: bool,
    pub require_approval_for_tests: bool,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            default_policy: PolicyMode::Interactive,
            workspace_only: true,
            allow_network: false,
            allow_provider_requests: false,
            allow_external_filesystem: false,
            require_approval_for_writes: true,
            require_approval_for_shell: true,
            require_approval_for_tests: true,
        }
    }
}

/// Policy enforcement mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyMode {
    /// Only read-oriented actions are permitted.
    ReadOnly,
    /// Actions marked as requiring approval block until a human decides.
    #[default]
    Interactive,
    /// Non-sensitive actions are auto-approved. Destructive and boundary
    /// violations remain denied.
    AutoApprove,
}

impl PolicyMode {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Interactive => "interactive",
            Self::AutoApprove => "auto_approve",
        }
    }

    /// Parses the persisted/label representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "read_only" => Some(Self::ReadOnly),
            "interactive" => Some(Self::Interactive),
            "auto_approve" => Some(Self::AutoApprove),
            _ => None,
        }
    }
}

/// Process execution limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExecutionConfig {
    /// Default timeout in seconds for a single process.
    pub default_timeout: u64,
    /// Maximum bytes captured from each of stdout/stderr.
    pub max_output_bytes: usize,
    pub max_concurrent_processes: usize,
}

impl Default for ExecutionConfig {
    fn default() -> Self {
        Self {
            default_timeout: 120,
            max_output_bytes: 1_048_576,
            max_concurrent_processes: 4,
        }
    }
}

/// Persistence backend.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageBackend {
    #[default]
    Sqlite,
    Memory,
}

/// Storage configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StorageConfig {
    pub backend: StorageBackend,
    pub path: PathBuf,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            backend: StorageBackend::Sqlite,
            path: PathBuf::from("~/.local/share/ohmyhack/ohmyhack.db"),
        }
    }
}

impl StorageConfig {
    /// Storage path with a leading `~` expanded to the current home directory.
    #[must_use]
    pub fn resolved_path(&self) -> PathBuf {
        expand_tilde(&self.path)
    }
}

/// Supported provider families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Anthropic,
    #[serde(rename = "openai")]
    OpenAi,
    Google,
    Ollama,
    #[serde(rename = "openai_compatible")]
    OpenAiCompatible,
    Vllm,
}

impl ProviderKind {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Google => "google",
            Self::Ollama => "ollama",
            Self::OpenAiCompatible => "openai_compatible",
            Self::Vllm => "vllm",
        }
    }

    /// Conventional API-key environment variable, when the provider needs one.
    #[must_use]
    pub const fn default_api_key_env(self) -> Option<&'static str> {
        match self {
            Self::Anthropic => Some("ANTHROPIC_API_KEY"),
            Self::OpenAi => Some("OPENAI_API_KEY"),
            Self::Google => Some("GEMINI_API_KEY"),
            Self::Ollama | Self::Vllm | Self::OpenAiCompatible => None,
        }
    }

    /// Returns whether the provider requires an API key.
    #[must_use]
    pub const fn requires_api_key(self) -> bool {
        matches!(self, Self::Anthropic | Self::OpenAi | Self::Google)
    }
}

/// Per-provider configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
}

impl ProviderConfig {
    /// Environment variable that holds this provider's credential, if any.
    #[must_use]
    pub fn api_key_env(&self) -> Option<&str> {
        self.api_key_env
            .as_deref()
            .or_else(|| self.kind.default_api_key_env())
    }

    /// Returns whether the credential environment variable is currently set.
    #[must_use]
    pub fn credential_present(&self) -> bool {
        self.api_key_env()
            .map(|name| env::var_os(name).is_some_and(|value| !value.is_empty()))
            .unwrap_or(true)
    }
}

const fn default_true() -> bool {
    true
}

fn default_providers() -> BTreeMap<String, ProviderConfig> {
    let entries = [
        (
            "anthropic",
            ProviderConfig {
                kind: ProviderKind::Anthropic,
                enabled: true,
                base_url: Some("https://api.anthropic.com".into()),
                api_key_env: Some("ANTHROPIC_API_KEY".into()),
                default_model: Some("claude-sonnet".into()),
            },
        ),
        (
            "openai",
            ProviderConfig {
                kind: ProviderKind::OpenAi,
                enabled: true,
                base_url: Some("https://api.openai.com/v1".into()),
                api_key_env: Some("OPENAI_API_KEY".into()),
                default_model: Some("gpt-5".into()),
            },
        ),
        (
            "google",
            ProviderConfig {
                kind: ProviderKind::Google,
                enabled: true,
                base_url: Some("https://generativelanguage.googleapis.com".into()),
                api_key_env: Some("GEMINI_API_KEY".into()),
                default_model: Some("gemini-2.5-pro".into()),
            },
        ),
        (
            "ollama",
            ProviderConfig {
                kind: ProviderKind::Ollama,
                enabled: true,
                base_url: Some("http://127.0.0.1:11434".into()),
                api_key_env: None,
                default_model: Some("llama3.2".into()),
            },
        ),
    ];
    entries
        .into_iter()
        .map(|(name, config)| (name.to_owned(), config))
        .collect()
}

/// Severity of a validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueSeverity {
    Error,
    Warning,
}

/// One validation finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigIssue {
    pub field: String,
    pub message: String,
    pub severity: IssueSeverity,
}

impl ConfigIssue {
    fn error(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
            severity: IssueSeverity::Error,
        }
    }

    fn warning(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
            severity: IssueSeverity::Warning,
        }
    }
}

/// Result of loading a configuration file.
#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub config: Config,
    /// Path that was loaded, or `None` when built-in defaults were used.
    pub path: Option<PathBuf>,
    /// Whether the path was passed explicitly (missing explicit file is an error).
    pub explicit: bool,
}

/// Configuration errors.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("configuration file not found: {0}")]
    NotFound(PathBuf),
    #[error("configuration file already exists: {0} (use --force to overwrite)")]
    AlreadyExists(PathBuf),
    #[error("failed to read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("invalid TOML in {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("failed to serialize configuration: {0}")]
    Serialize(String),
}

impl Config {
    /// Parses configuration from a TOML string.
    pub fn from_toml(raw: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(raw)
    }

    /// Loads an explicit path, or the default path when `explicit` is `None`.
    pub fn load(explicit: Option<&Path>) -> Result<LoadedConfig, ConfigError> {
        let is_explicit = explicit.is_some();
        let path = explicit
            .map(Path::to_path_buf)
            .unwrap_or_else(default_config_path);

        match fs::read_to_string(&path) {
            Ok(raw) => {
                let config = Self::from_toml(&raw).map_err(|source| ConfigError::Parse {
                    path: path.clone(),
                    source,
                })?;
                Ok(LoadedConfig {
                    config,
                    path: Some(path),
                    explicit: is_explicit,
                })
            }
            Err(source) if source.kind() == io::ErrorKind::NotFound => {
                if is_explicit {
                    Err(ConfigError::NotFound(path))
                } else {
                    Ok(LoadedConfig {
                        config: Self::default(),
                        path: None,
                        explicit: false,
                    })
                }
            }
            Err(source) => Err(ConfigError::Read { path, source }),
        }
    }

    /// Validates semantic constraints and returns deterministic findings.
    #[must_use]
    pub fn validate(&self) -> Vec<ConfigIssue> {
        let mut issues = Vec::new();

        if self.general.default_provider.trim().is_empty() {
            issues.push(ConfigIssue::error(
                "general.default_provider",
                "default provider must not be empty",
            ));
        } else {
            match self.providers.get(&self.general.default_provider) {
                None => issues.push(ConfigIssue::warning(
                    "general.default_provider",
                    "default provider has no [providers.*] entry",
                )),
                Some(provider) if !provider.enabled => issues.push(ConfigIssue::error(
                    "general.default_provider",
                    "default provider is disabled",
                )),
                Some(_) => {}
            }
        }

        if self.general.default_model.trim().is_empty() {
            issues.push(ConfigIssue::warning(
                "general.default_model",
                "default model is empty; the provider adapter will choose one",
            ));
        }
        if self.general.max_iterations == 0 {
            issues.push(ConfigIssue::error(
                "general.max_iterations",
                "max_iterations must be greater than zero",
            ));
        } else if self.general.max_iterations > 500 {
            issues.push(ConfigIssue::warning(
                "general.max_iterations",
                "very high iteration limit increases runaway risk",
            ));
        }

        if self.agent.max_tool_calls == 0 {
            issues.push(ConfigIssue::error(
                "agent.max_tool_calls",
                "max_tool_calls must be greater than zero",
            ));
        }
        if self.agent.max_execution_seconds == 0 {
            issues.push(ConfigIssue::error(
                "agent.max_execution_seconds",
                "max_execution_seconds must be greater than zero",
            ));
        }
        if self.agent.context_budget < 1_024 {
            issues.push(ConfigIssue::error(
                "agent.context_budget",
                "context_budget is too small to hold system instructions",
            ));
        } else if self.agent.context_budget > 4_000_000 {
            issues.push(ConfigIssue::warning(
                "agent.context_budget",
                "context budget exceeds 4M tokens; verify provider limits",
            ));
        }

        if self.security.default_policy == PolicyMode::AutoApprove {
            issues.push(ConfigIssue::warning(
                "security.default_policy",
                "auto_approve skips human review for non-destructive actions",
            ));
        }
        if !self.security.workspace_only {
            issues.push(ConfigIssue::warning(
                "security.workspace_only",
                "filesystem access is not limited to the workspace",
            ));
        }
        if self.security.allow_network {
            issues.push(ConfigIssue::warning(
                "security.allow_network",
                "network access is enabled for tools",
            ));
        }
        if self.security.allow_external_filesystem {
            issues.push(ConfigIssue::warning(
                "security.allow_external_filesystem",
                "tools may read/write paths outside the workspace",
            ));
        }
        if !self.security.require_approval_for_writes {
            issues.push(ConfigIssue::warning(
                "security.require_approval_for_writes",
                "file writes will not require approval",
            ));
        }
        if !self.security.require_approval_for_shell {
            issues.push(ConfigIssue::warning(
                "security.require_approval_for_shell",
                "shell commands will not require approval",
            ));
        }

        if self.execution.default_timeout == 0 {
            issues.push(ConfigIssue::error(
                "execution.default_timeout",
                "default_timeout must be greater than zero",
            ));
        }
        if self.execution.max_output_bytes < 1_024 {
            issues.push(ConfigIssue::error(
                "execution.max_output_bytes",
                "max_output_bytes must be at least 1024",
            ));
        }
        if self.execution.max_concurrent_processes == 0 {
            issues.push(ConfigIssue::error(
                "execution.max_concurrent_processes",
                "max_concurrent_processes must be greater than zero",
            ));
        } else if self.execution.max_concurrent_processes > 64 {
            issues.push(ConfigIssue::warning(
                "execution.max_concurrent_processes",
                "more than 64 concurrent processes risks resource exhaustion",
            ));
        }

        let enabled: Vec<(&String, &ProviderConfig)> = self
            .providers
            .iter()
            .filter(|(_, provider)| provider.enabled)
            .collect();
        if enabled.is_empty() {
            issues.push(ConfigIssue::error(
                "providers",
                "at least one provider must be enabled",
            ));
        }

        for (name, provider) in enabled {
            let field = format!("providers.{name}");
            match provider.base_url.as_deref() {
                Some(url) if url.starts_with("http://") || url.starts_with("https://") => {
                    if url.len() < 10 {
                        issues.push(ConfigIssue::warning(
                            field.clone(),
                            "base_url looks incomplete",
                        ));
                    }
                }
                Some(url) if !url.is_empty() => issues.push(ConfigIssue::error(
                    field.clone(),
                    format!("base_url must start with http:// or https:// (got {url:?})"),
                )),
                _ => {
                    if provider.kind.requires_api_key() {
                        issues.push(ConfigIssue::warning(
                            field.clone(),
                            "cloud provider has no base_url; adapter default will be used",
                        ));
                    }
                }
            }
            if provider
                .default_model
                .as_deref()
                .is_some_and(|model| model.trim().is_empty())
            {
                issues.push(ConfigIssue::warning(
                    field.clone(),
                    "default_model is empty",
                ));
            }
            if provider
                .api_key_env
                .as_deref()
                .is_some_and(|name| name.trim().is_empty())
            {
                issues.push(ConfigIssue::error(
                    field.clone(),
                    "api_key_env must not be empty",
                ));
            }
        }

        if self.storage.path.as_os_str().is_empty() {
            issues.push(ConfigIssue::error(
                "storage.path",
                "storage path must not be empty",
            ));
        } else if self.storage.path.is_relative() && !self.storage.path.starts_with("~") {
            issues.push(ConfigIssue::warning(
                "storage.path",
                "storage path is relative; it will resolve from the current directory",
            ));
        }

        issues.sort_by(|a, b| {
            a.field
                .cmp(&b.field)
                .then_with(|| a.message.cmp(&b.message))
        });
        issues
    }

    /// Returns whether validation produced any errors.
    #[must_use]
    pub fn has_errors(issues: &[ConfigIssue]) -> bool {
        issues
            .iter()
            .any(|issue| issue.severity == IssueSeverity::Error)
    }

    /// Serializes the configuration as TOML.
    pub fn to_toml(&self) -> Result<String, ConfigError> {
        toml::to_string_pretty(self).map_err(|error| ConfigError::Serialize(error.to_string()))
    }
}

/// Returns the default configuration path.
///
/// Resolution order: `OHMYHACK_CONFIG`, `XDG_CONFIG_HOME/ohmyhack/config.toml`,
/// `~/.config/ohmyhack/config.toml`.
#[must_use]
pub fn default_config_path() -> PathBuf {
    if let Some(path) = non_empty_env("OHMYHACK_CONFIG") {
        return PathBuf::from(path);
    }
    if let Some(path) = non_empty_env("XDG_CONFIG_HOME") {
        return PathBuf::from(path).join("ohmyhack").join("config.toml");
    }
    home_dir()
        .map(|home| home.join(".config/ohmyhack/config.toml"))
        .unwrap_or_else(|| PathBuf::from(".ohmyhack/config.toml"))
}

/// Returns the default database path.
///
/// Resolution order: `OHMYHACK_DATA_DIR`, `XDG_DATA_HOME/ohmyhack/ohmyhack.db`,
/// `~/.local/share/ohmyhack/ohmyhack.db`.
#[must_use]
pub fn default_data_path() -> PathBuf {
    if let Some(path) = non_empty_env("OHMYHACK_DATA_DIR") {
        return PathBuf::from(path);
    }
    if let Some(path) = non_empty_env("XDG_DATA_HOME") {
        return PathBuf::from(path).join("ohmyhack").join("ohmyhack.db");
    }
    home_dir()
        .map(|home| home.join(".local/share/ohmyhack/ohmyhack.db"))
        .unwrap_or_else(|| PathBuf::from(".ohmyhack/ohmyhack.db"))
}

/// Expands a leading `~` or `~/` to the current home directory.
#[must_use]
pub fn expand_tilde(path: &Path) -> PathBuf {
    let Some(raw) = path.to_str() else {
        return path.to_path_buf();
    };
    if raw == "~" {
        return home_dir().unwrap_or_else(|| path.to_path_buf());
    }
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = home_dir()
    {
        return home.join(rest);
    }
    path.to_path_buf()
}

fn non_empty_env(name: &str) -> Option<String> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned())
}

fn home_dir() -> Option<PathBuf> {
    non_empty_env("HOME").map(PathBuf::from)
}

/// Writes the default template to `path`.
pub fn write_template(path: &Path, force: bool) -> Result<(), ConfigError> {
    if path.exists() && !force {
        return Err(ConfigError::AlreadyExists(path.to_path_buf()));
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(path, DEFAULT_CONFIG_TEMPLATE).map_err(|source| ConfigError::Write {
        path: path.to_path_buf(),
        source,
    })?;
    restrict_permissions(path)?;
    Ok(())
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) -> Result<(), ConfigError> {
    use std::os::unix::fs::PermissionsExt;
    let permissions = fs::Permissions::from_mode(0o600);
    fs::set_permissions(path, permissions).map_err(|source| ConfigError::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> Result<(), ConfigError> {
    Ok(())
}

/// Updates `general.default_provider` in a config file, creating it if needed.
///
/// The file is rewritten via `toml::Value`, so comments are not preserved.
pub fn set_default_provider(path: &Path, provider: &str) -> Result<(), ConfigError> {
    update_general(path, "default_provider", provider)
}

/// Updates `general.default_model` in a config file, creating it if needed.
///
/// The file is rewritten via `toml::Value`, so comments are not preserved.
pub fn set_default_model(path: &Path, model: &str) -> Result<(), ConfigError> {
    update_general(path, "default_model", model)
}

fn update_general(path: &Path, key: &str, value: &str) -> Result<(), ConfigError> {
    update_section_string(path, "general", key, value)
}

/// Updates `security.default_policy` in a config file, creating it if needed.
///
/// The file is rewritten via `toml::Value`, so comments are not preserved.
pub fn set_policy_mode(path: &Path, mode: PolicyMode) -> Result<(), ConfigError> {
    update_section_string(path, "security", "default_policy", mode.as_str())
}

fn update_section_string(
    path: &Path,
    section: &str,
    key: &str,
    value: &str,
) -> Result<(), ConfigError> {
    let mut document: toml::Value = if path.exists() {
        let raw = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&raw).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        })?
    } else {
        let default = Config::default();
        toml::Value::try_from(&default)
            .map_err(|error| ConfigError::Serialize(error.to_string()))?
    };

    let table = document
        .as_table_mut()
        .ok_or_else(|| ConfigError::Serialize("configuration root is not a TOML table".into()))?;
    let entry = table
        .entry(section.to_owned())
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    let entry = entry.as_table_mut().ok_or_else(|| {
        ConfigError::Serialize(format!("configuration field `{section}` is not a table"))
    })?;
    entry.insert(key.to_owned(), toml::Value::String(value.to_owned()));

    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let rendered = toml::to_string_pretty(&document)
        .map_err(|error| ConfigError::Serialize(error.to_string()))?;
    fs::write(path, rendered).map_err(|source| ConfigError::Write {
        path: path.to_path_buf(),
        source,
    })?;
    restrict_permissions(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn default_config_matches_template() {
        let from_template = Config::from_toml(DEFAULT_CONFIG_TEMPLATE).unwrap();
        assert_eq!(from_template, Config::default());
    }

    #[test]
    fn default_config_has_no_validation_errors() {
        let issues = Config::default().validate();
        assert!(
            !Config::has_errors(&issues),
            "unexpected errors: {issues:?}"
        );
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let error = Config::from_toml("[general]\nnot_a_field = true\n").unwrap_err();
        assert!(error.to_string().contains("unknown field"));
    }

    #[test]
    fn invalid_limits_are_errors() {
        let mut config = Config::default();
        config.general.max_iterations = 0;
        config.agent.max_tool_calls = 0;
        config.execution.default_timeout = 0;
        config.execution.max_output_bytes = 1;
        let issues = config.validate();
        assert!(Config::has_errors(&issues));
        for field in [
            "general.max_iterations",
            "agent.max_tool_calls",
            "execution.default_timeout",
            "execution.max_output_bytes",
        ] {
            assert!(
                issues
                    .iter()
                    .any(|issue| issue.field == field && issue.severity == IssueSeverity::Error),
                "missing error for {field}"
            );
        }
    }

    #[test]
    fn disabled_default_provider_is_an_error() {
        let mut config = Config::default();
        config
            .providers
            .get_mut(&config.general.default_provider)
            .unwrap()
            .enabled = false;
        let issues = config.validate();
        assert!(issues.iter().any(|issue| {
            issue.field == "general.default_provider" && issue.severity == IssueSeverity::Error
        }));
    }

    #[test]
    fn update_default_provider_persists() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        write_template(&path, false).unwrap();
        set_default_provider(&path, "ollama").unwrap();
        set_default_model(&path, "qwen3-coder").unwrap();

        let loaded = Config::load(Some(&path)).unwrap();
        assert_eq!(loaded.config.general.default_provider, "ollama");
        assert_eq!(loaded.config.general.default_model, "qwen3-coder");
    }

    #[test]
    fn explicit_missing_file_is_an_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing.toml");
        assert!(matches!(
            Config::load(Some(&path)),
            Err(ConfigError::NotFound(_))
        ));
    }

    #[test]
    fn tilde_is_expanded() {
        if home_dir().is_some() {
            let expanded = expand_tilde(Path::new("~/config.toml"));
            assert!(!expanded.to_string_lossy().starts_with('~'));
            assert!(expanded.ends_with("config.toml"));
        }
        assert_eq!(
            expand_tilde(Path::new("/etc/ohmyhack.toml")),
            Path::new("/etc/ohmyhack.toml")
        );
    }

    #[test]
    fn template_permissions_are_restricted_on_unix() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        write_template(&path, false).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }
}
