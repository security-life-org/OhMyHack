//! `ohmyhack model`.

use crate::app::App;
use crate::cli::{ModelArgs, ModelCommand};
use crate::error::{CliError, CliResult};
use ohmyhack_core::config::{Config, set_default_model};
use serde_json::json;

/// Dispatches model subcommands.
pub fn execute(app: &App, args: ModelArgs) -> CliResult<()> {
    match args.command {
        ModelCommand::List => list(app),
        ModelCommand::Set { model } => set(app, &model),
    }
}

fn list(app: &App) -> CliResult<()> {
    let entries: Vec<serde_json::Value> = app
        .config
        .providers
        .iter()
        .map(|(name, provider)| {
            json!({
                "provider": name,
                "kind": provider.kind.as_str(),
                "enabled": provider.enabled,
                "default_model": provider.default_model,
                "selected": *name == app.config.general.default_provider,
            })
        })
        .collect();

    app.output.structured(
        &json!({
            "default_provider": app.config.general.default_provider,
            "default_model": app.config.general.default_model,
            "providers": entries,
        }),
        || {
            app.output.line(format!(
                "default: {} / {}",
                app.config.general.default_provider, app.config.general.default_model
            ));
            for (name, provider) in &app.config.providers {
                let marker = if *name == app.config.general.default_provider {
                    "*"
                } else {
                    " "
                };
                let model = provider.default_model.as_deref().unwrap_or("-");
                let state = if provider.enabled { "" } else { " (disabled)" };
                app.output
                    .line(format!("{marker} {name:<12} {model}{state}"));
            }
        },
    );
    Ok(())
}

fn set(app: &App, model: &str) -> CliResult<()> {
    if model.trim().is_empty() {
        return Err(CliError::Usage("model name must not be empty".into()));
    }
    let path = app.resolved_config_path();
    set_default_model(&path, model)?;

    let reloaded = Config::load(Some(&path))?;
    app.output.structured(
        &json!({
            "path": path.display().to_string(),
            "default_model": reloaded.config.general.default_model,
            "warning": "provider adapters are stubs in Phase 0; a model change does not enable HTTP transport"
        }),
        || {
            app.output.line(format!(
                "default model is now {:?} ({})",
                reloaded.config.general.default_model,
                path.display()
            ));
            app.output.warn(
                "provider adapters are stubs in Phase 0; changing the model does not enable HTTP transport",
            );
        },
    );
    Ok(())
}
