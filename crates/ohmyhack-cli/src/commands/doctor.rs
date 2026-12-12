//! `ohmyhack doctor`.

use crate::app::App;
use crate::error::CliResult;
use ohmyhack_core::config::IssueSeverity;
use ohmyhack_provider::adapter_info;
use ohmyhack_tools::builtin_registry;
use serde_json::json;

/// Runs environment and configuration diagnostics.
pub fn execute(app: &App) -> CliResult<()> {
    let config_issues = app.config.validate();
    let errors = config_issues
        .iter()
        .filter(|issue| issue.severity == IssueSeverity::Error)
        .count();
    let warnings = config_issues
        .iter()
        .filter(|issue| issue.severity == IssueSeverity::Warning)
        .count();
    let policy_ok = app.policy().is_ok();
    let registry = builtin_registry().map_err(|error| {
        crate::error::CliError::Message(format!("built-in tool registry failed: {error}"))
    })?;
    let implemented = registry
        .list()
        .iter()
        .filter(|info| info.implemented)
        .count();

    let providers: Vec<_> = app
        .config
        .providers
        .iter()
        .map(|(name, provider)| {
            json!({
                "name": name,
                "enabled": provider.enabled,
                "credential_present": provider.credential_present(),
                "api_key_env": provider.api_key_env(),
                "transport_implemented": adapter_info(provider.kind).implemented,
            })
        })
        .collect();

    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "config": {
            "path": app.resolved_config_path().display().to_string(),
            "exists": app.resolved_config_path().exists(),
            "errors": errors,
            "warnings": warnings,
        },
        "workspace": {
            "path": app.workspace.display().to_string(),
            "readable": std::fs::read_dir(&app.workspace).is_ok(),
        },
        "policy": {
            "engine_ready": policy_ok,
            "mode": app.config.security.default_policy.as_str(),
        },
        "tools": {
            "total": registry.len(),
            "implemented": implemented,
        },
        "providers": providers,
        "storage": {
            "configured_backend": format!("{:?}", app.config.storage.backend),
            "sqlite_feature": app.sessions_persist(),
        },
    });

    app.output.structured(&report, || {
        app.output.line(format!(
            "ohmyhack {} ({} {})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
        let config_path = app.resolved_config_path();
        app.output.line(format!(
            "config: {} ({})",
            config_path.display(),
            if config_path.exists() {
                "present"
            } else {
                "built-in defaults"
            }
        ));
        app.output.line(format!(
            "config validation: {errors} error(s), {warnings} warning(s)"
        ));
        app.output.line(format!(
            "workspace: {} ({})",
            app.workspace.display(),
            if std::fs::read_dir(&app.workspace).is_ok() {
                "readable"
            } else {
                "unreadable"
            }
        ));
        app.output.line(format!(
            "policy engine: {} (mode: {})",
            if policy_ok { "ready" } else { "failed" },
            app.config.security.default_policy.as_str()
        ));
        app.output.line(format!(
            "tools: {} registered, {implemented} implemented",
            registry.len()
        ));
        app.output.line(format!(
            "storage: {:?} (sqlite feature: {})",
            app.config.storage.backend,
            if app.sessions_persist() { "on" } else { "off" }
        ));
        app.output.title("providers");
        for (name, provider) in &app.config.providers {
            let key = if provider.credential_present() {
                "credential present"
            } else {
                "credential missing"
            };
            let transport = if adapter_info(provider.kind).implemented {
                "http"
            } else {
                "stub"
            };
            app.output.line(format!(
                "  {name:<12} {:<9} {key:<18} transport={transport}",
                if provider.enabled {
                    "enabled"
                } else {
                    "disabled"
                }
            ));
        }
        if !app.sessions_persist() {
            app.output.warn(
                "the sqlite feature is off; session commands operate on an empty in-memory store",
            );
        }
        if errors > 0 {
            app.output
                .warn("configuration has errors; run `ohmyhack config validate`");
        }
    });

    Ok(())
}
