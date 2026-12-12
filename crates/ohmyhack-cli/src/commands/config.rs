//! `ohmyhack config`.

use crate::app::App;
use crate::cli::PolicyModeArg;
use crate::error::{CliError, CliResult};
use ohmyhack_core::config::{
    Config, DEFAULT_CONFIG_TEMPLATE, IssueSeverity, PolicyMode, set_policy_mode,
};
use serde_json::json;

/// Prints the resolved configuration path.
pub fn path(app: &App) -> CliResult<()> {
    let path = app.resolved_config_path();
    let exists = path.exists();
    app.output.structured(
        &json!({
            "path": path.display().to_string(),
            "exists": exists,
            "explicit": app.config_explicit
        }),
        || {
            app.output.line(path.display().to_string());
            if !exists {
                app.output
                    .line("(file does not exist; built-in defaults are in effect)");
            }
        },
    );
    Ok(())
}

/// Prints the effective configuration as TOML.
pub fn show(app: &App) -> CliResult<()> {
    let rendered = app.config.to_toml()?;
    app.output.structured(
        &json!({
            "config": app.config,
            "path": app.config_path.as_ref().map(|path| path.display().to_string()),
            "source": if app.config_path.is_some() { "file" } else { "defaults" }
        }),
        || {
            app.output.line(format!(
                "# effective configuration ({})",
                app.config_path.as_ref().map_or_else(
                    || "built-in defaults".into(),
                    |path| path.display().to_string()
                )
            ));
            print!("{rendered}");
        },
    );
    Ok(())
}

/// Prints the default configuration template.
pub fn template(app: &App) -> CliResult<()> {
    app.output
        .structured(&json!({ "template": DEFAULT_CONFIG_TEMPLATE }), || {
            print!("{DEFAULT_CONFIG_TEMPLATE}")
        });
    Ok(())
}

/// Validates the configuration and reports every finding.
pub fn validate(app: &App) -> CliResult<()> {
    let issues = app.config.validate();
    let errors = issues
        .iter()
        .filter(|issue| issue.severity == IssueSeverity::Error)
        .count();
    let warnings = issues.len() - errors;

    app.output.structured(
        &json!({
            "valid": errors == 0,
            "errors": errors,
            "warnings": warnings,
            "path": app.config_path.as_ref().map(|path| path.display().to_string()),
            "issues": issues,
        }),
        || {
            for issue in &issues {
                let label = match issue.severity {
                    IssueSeverity::Error => "error",
                    IssueSeverity::Warning => "warning",
                };
                app.output
                    .line(format!("{label}: {}: {}", issue.field, issue.message));
            }
            if issues.is_empty() {
                app.output.line("configuration is valid");
            } else {
                app.output
                    .line(format!("{errors} error(s), {warnings} warning(s)"));
            }
        },
    );

    if errors > 0 {
        return Err(CliError::Message(format!(
            "configuration has {errors} error(s)"
        )));
    }
    Ok(())
}

/// Updates `security.default_policy`.
pub fn set_policy(app: &App, mode: PolicyModeArg) -> CliResult<()> {
    let mode = match mode {
        PolicyModeArg::ReadOnly => PolicyMode::ReadOnly,
        PolicyModeArg::Interactive => PolicyMode::Interactive,
        PolicyModeArg::AutoApprove => PolicyMode::AutoApprove,
    };
    let path = app.resolved_config_path();
    set_policy_mode(&path, mode)?;

    // Re-read to prove the written file parses.
    let reloaded = Config::load(Some(&path))?;
    if reloaded.config.security.default_policy != mode {
        return Err(CliError::Message(
            "configuration was written but did not round-trip".into(),
        ));
    }

    app.output.structured(
        &json!({
            "path": path.display().to_string(),
            "default_policy": mode.as_str()
        }),
        || {
            app.output.line(format!(
                "set security.default_policy = \"{}\" in {}",
                mode.as_str(),
                path.display()
            ));
        },
    );
    Ok(())
}
