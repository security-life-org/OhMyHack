//! Shared application state for every command.

use crate::cli::Cli;
use crate::error::{CliError, CliResult};
use crate::output::Output;
use ohmyhack_core::config::{Config, LoadedConfig};
use ohmyhack_policy::PolicyEngine;
#[cfg(not(feature = "sqlite"))]
use ohmyhack_session::InMemoryStore;
use ohmyhack_session::SessionStore;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Fully resolved execution context.
#[derive(Debug)]
pub struct App {
    pub config: Config,
    pub config_path: Option<PathBuf>,
    pub config_explicit: bool,
    pub workspace: PathBuf,
    pub output: Output,
}

impl App {
    /// Loads configuration and resolves the workspace.
    pub fn load(cli: &Cli) -> CliResult<Self> {
        let workspace = match &cli.workspace {
            Some(path) => path.clone(),
            None => std::env::current_dir().map_err(CliError::Io)?,
        };
        if !workspace.exists() {
            return Err(CliError::WorkspaceMissing(workspace));
        }
        let workspace = workspace
            .canonicalize()
            .map_err(|_| CliError::WorkspaceMissing(workspace.clone()))?;
        if !workspace.is_dir() {
            return Err(CliError::Usage(format!(
                "workspace is not a directory: {}",
                workspace.display()
            )));
        }

        let LoadedConfig {
            config,
            path,
            explicit,
        } = Config::load(cli.config.as_deref())?;

        Ok(Self {
            config,
            config_path: path,
            config_explicit: explicit,
            workspace,
            output: Output::new(cli.json, cli.quiet, cli.verbose),
        })
    }

    /// Builds a policy engine bound to the workspace.
    pub fn policy(&self) -> Result<PolicyEngine, CliError> {
        Ok(PolicyEngine::new(&self.config.security, &self.workspace)?)
    }

    /// Resolved path of the configuration file in use.
    #[must_use]
    pub fn resolved_config_path(&self) -> PathBuf {
        self.config_path
            .clone()
            .unwrap_or_else(ohmyhack_core::config::default_config_path)
    }

    /// Opens the session store for this process.
    ///
    /// Without the `sqlite` feature this is an in-memory store, so sessions do
    /// not survive process exit. Commands state that explicitly.
    pub async fn store(&self) -> Result<Arc<dyn SessionStore>, CliError> {
        #[cfg(feature = "sqlite")]
        {
            use ohmyhack_session::SqliteSessionStore;
            let path = self.config.storage.resolved_path();
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                std::fs::create_dir_all(parent)?;
            }
            let store = SqliteSessionStore::connect(&path).await?;
            Ok(Arc::new(store))
        }
        #[cfg(not(feature = "sqlite"))]
        {
            Ok(Arc::new(InMemoryStore::new()))
        }
    }

    /// Whether sessions persist across process invocations.
    #[must_use]
    pub const fn sessions_persist(&self) -> bool {
        cfg!(feature = "sqlite")
    }

    /// Absolute path helper used by diagnostics.
    #[must_use]
    pub fn path(&self, path: impl AsRef<Path>) -> PathBuf {
        self.workspace.join(path)
    }
}
