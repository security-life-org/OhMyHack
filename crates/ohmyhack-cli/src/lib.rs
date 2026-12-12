//! Command-line interface for ohmyhack.
//!
//! Phase 0 surfaces are real: configuration management, workspace inspection,
//! tool catalog, policy audit, environment diagnostics, and the context
//! preparation path. The agent's model/tool loop returns an explicit
//! `not implemented` error rather than a fabricated answer.

pub mod app;
pub mod cli;
pub mod commands;
pub mod error;
pub mod findings;
pub mod output;

pub use app::App;
pub use cli::Cli;
pub use error::{CliError, ExitCode};
