//! `ohmyhack provider`.

use crate::app::App;
use crate::cli::{ProviderArgs, ProviderCommand};
use crate::error::{CliError, CliResult};
use ohmyhack_core::Message;
use ohmyhack_provider::{CompletionRequest, adapter_info};
use serde_json::json;

/// Dispatches provider subcommands.
pub async fn execute(app: &App, args: ProviderArgs) -> CliResult<()> {
    match args.command {
        ProviderCommand::List => list(app),
        ProviderCommand::Show { name } => show(app, &name),
        ProviderCommand::Test { name } => test(app, &name).await,
    }
}

fn credential_state(config: &ohmyhack_core::config::ProviderConfig) -> (Option<String>, bool) {
    let variable = config.api_key_env().map(str::to_owned);
    let present = config.credential_present();
    (variable, present)
}

fn list(app: &App) -> CliResult<()> {
    let providers: Vec<_> = app
        .config
        .providers
        .iter()
        .map(|(name, provider)| {
            let info = adapter_info(provider.kind);
            let (env, present) = credential_state(provider);
            json!({
                "name": name,
                "kind": provider.kind.as_str(),
                "enabled": provider.enabled,
                "default_model": provider.default_model,
                "base_url": provider.base_url,
                "api_key_env": env,
                "credential_present": present,
                "adapter_implemented": info.implemented,
                "adapter_notes": info.notes,
            })
        })
        .collect();

    app.output
        .structured(&json!({ "providers": providers }), || {
            for (name, provider) in &app.config.providers {
                let info = adapter_info(provider.kind);
                let state = if provider.enabled {
                    "enabled"
                } else {
                    "disabled"
                };
                let transport = if info.implemented {
                    "http"
                } else {
                    "stub (Phase 1)"
                };
                app.output.line(format!(
                    "{name:<12} {:<18} {state:<9} transport={transport}",
                    provider.kind.as_str()
                ));
            }
        });
    Ok(())
}

fn provider_config<'a>(
    app: &'a App,
    name: &str,
) -> CliResult<&'a ohmyhack_core::config::ProviderConfig> {
    app.config
        .providers
        .get(name)
        .ok_or_else(|| CliError::Usage(format!("unknown provider `{name}`")))
}

fn show(app: &App, name: &str) -> CliResult<()> {
    let provider = provider_config(app, name)?;
    let info = adapter_info(provider.kind);
    let (env, present) = credential_state(provider);
    app.output.structured(
        &json!({
            "name": name,
            "kind": provider.kind.as_str(),
            "enabled": provider.enabled,
            "base_url": provider.base_url,
            "api_key_env": env,
            "credential_present": present,
            "default_model": provider.default_model,
            "adapter_implemented": info.implemented,
            "adapter_notes": info.notes,
        }),
        || {
            app.output.line(format!("provider: {name}"));
            app.output.line(format!("kind: {}", provider.kind.as_str()));
            app.output.line(format!("enabled: {}", provider.enabled));
            app.output.line(format!(
                "base_url: {}",
                provider.base_url.as_deref().unwrap_or("-")
            ));
            app.output.line(format!(
                "api key: {} ({})",
                env.as_deref().unwrap_or("not required"),
                if present {
                    "present in environment"
                } else {
                    "not set"
                }
            ));
            app.output.line(format!(
                "default model: {}",
                provider.default_model.as_deref().unwrap_or("-")
            ));
            app.output.line(format!(
                "transport: {}",
                if info.implemented {
                    "implemented"
                } else {
                    info.notes
                }
            ));
        },
    );
    Ok(())
}

async fn test(app: &App, name: &str) -> CliResult<()> {
    super::run::require_provider_requests(&app.config)?;
    let (adapter, model, _) = super::run::live_provider(&app.config, name, None)?;
    let mut request = CompletionRequest::new(&model, vec![Message::user("Reply with OK.")]);
    request.max_tokens = Some(64);
    adapter.complete(request).await?;
    app.output.structured(
        &json!({ "provider": name, "model": model, "reachable": true }),
        || {
            app.output
                .line(format!("{name}: text completion succeeded"));
        },
    );
    Ok(())
}
