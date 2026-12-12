//! `ohmyhack workflow`: preview or send assessment workflow prompts.
//!
//! Sending is opt-in twice: `security.allow_provider_requests` must be enabled
//! and the operator must confirm the exact prompt from an interactive
//! terminal. The workflow never executes a tool, contacts a target, or writes
//! to the workspace.

use super::{
    plan::{self, Profile},
    run::{live_provider, require_provider_requests, terminal_text},
};
use crate::{
    App,
    cli::{WorkflowArgs, WorkflowCommand},
    error::{CliError, CliResult},
};
use ohmyhack_core::{Message, config::Config};
use ohmyhack_provider::{CompletionRequest, FinishReason};
use serde_json::json;
use std::io::{self, IsTerminal, Write};

pub(super) async fn execute(app: &App, args: WorkflowArgs) -> CliResult<()> {
    match args.command {
        WorkflowCommand::List => list(app),
        WorkflowCommand::Show {
            profile,
            objective,
            scope,
        } => show(app, profile, objective, scope),
        WorkflowCommand::Run {
            profile,
            objective,
            scope,
            preview,
            confirm,
            provider,
        } => {
            run(
                app,
                profile,
                objective,
                scope,
                preview,
                confirm,
                provider.as_deref(),
            )
            .await
        }
    }
}

fn list(app: &App) -> CliResult<()> {
    let workflows: Vec<_> = plan::catalog()
        .iter()
        .map(|workflow| {
            json!({
                "id": workflow.id,
                "title": workflow.title,
                "summary": workflow.summary,
                "authorization": workflow.authorization,
                "stages": workflow.stages.iter().map(|stage| stage.id).collect::<Vec<_>>(),
            })
        })
        .collect();
    app.output.structured(&json!({ "workflows": workflows }), || {
        app.output.title("Assessment workflows (offline catalog)");
        for workflow in plan::catalog() {
            app.output.line(format!(
                "{} — {}\n  {}",
                workflow.id, workflow.title, workflow.summary
            ));
        }
        app.output.line(
            "Use `ohmyhack plan PROFILE` for a checklist or `ohmyhack workflow run PROFILE --objective \"...\" --preview`.",
        );
    });
    Ok(())
}

fn show(
    app: &App,
    profile: Profile,
    objective: Option<String>,
    scope: Option<String>,
) -> CliResult<()> {
    plan::validate_fields(objective.as_deref(), scope.as_deref()).map_err(CliError::Usage)?;
    let rendered = plan::document(profile, objective.as_deref(), scope.as_deref(), true);
    app.output.structured(&rendered, || {
        app.output
            .line(plan::render_with(profile, objective.as_deref(), scope.as_deref()));
        app.output.title("model-facing prompt (not sent)");
        app.output
            .line(plan::build_prompt(profile, objective.as_deref(), scope.as_deref()));
        app.output.line(
            "Run the same command with --preview to inspect the destination, or --confirm to send after approval.",
        );
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn run(
    app: &App,
    profile: Profile,
    objective: String,
    scope: Option<String>,
    preview: bool,
    confirm: bool,
    provider_override: Option<&str>,
) -> CliResult<()> {
    if preview == confirm {
        return Err(CliError::Usage(
            "choose --preview to inspect the prompt or --confirm to send it; nothing was sent"
                .into(),
        ));
    }
    if objective.trim().is_empty() {
        return Err(CliError::Usage(
            "--objective must describe the authorized work; nothing was sent".into(),
        ));
    }
    plan::validate_fields(Some(&objective), scope.as_deref()).map_err(CliError::Usage)?;
    let workflow = plan::workflow(profile);
    let name = provider_override.unwrap_or(&app.config.general.default_provider);
    let prompt = plan::build_prompt(profile, Some(&objective), scope.as_deref());

    if preview {
        let (provider, model) = destination(&app.config, name)?;
        app.output.structured(
            &json!({
                "workflow": workflow.id,
                "title": workflow.title,
                "authorization": workflow.authorization,
                "provider": provider,
                "model": model,
                "prompt": prompt,
                "sent": false,
            }),
            || {
                app.output.title(format!(
                    "Workflow preview: {} ({}) — not sent",
                    workflow.title, workflow.id
                ));
                app.output
                    .line(format!("Authorization: {}", workflow.authorization));
                app.output
                    .line(format!("Destination: {provider} / {model}"));
                app.output
                    .line(format!("Payload ({} bytes):", prompt.len()));
                app.output.line(&prompt);
            },
        );
        return Ok(());
    }

    require_provider_requests(&app.config)?;
    if app.output.json
        || app.output.quiet
        || !io::stdin().is_terminal()
        || !io::stderr().is_terminal()
    {
        return Err(CliError::Usage(
            "--confirm requires an interactive terminal; use --preview for scripted inspection"
                .into(),
        ));
    }
    let (provider, model, endpoint) = live_provider(&app.config, name, None)?;
    {
        let mut terminal = io::stderr().lock();
        writeln!(terminal, "Workflow: {} ({})", workflow.title, workflow.id)?;
        writeln!(terminal, "Authorization: {}", workflow.authorization)?;
        writeln!(terminal, "Provider: {}", terminal_text(name))?;
        writeln!(terminal, "Endpoint: {}", terminal_text(&endpoint))?;
        // JSON quoting keeps control characters visible in the approval view.
        writeln!(
            terminal,
            "{}",
            json!({"model": model, "workflow": workflow.id, "prompt": prompt})
        )?;
        write!(terminal, "Send this exact workflow prompt? Type yes: ")?;
        terminal.flush()?;
    }
    let mut response = String::new();
    io::stdin().read_line(&mut response)?;
    if response.trim() != "yes" {
        writeln!(io::stderr().lock(), "Cancelled; nothing sent.")?;
        return Ok(());
    }

    let answer = provider
        .complete(CompletionRequest::new(model, vec![Message::user(prompt)]))
        .await?;
    let text = answer.text_content();
    app.output.structured(
        &json!({
            "workflow": workflow.id,
            "provider": name,
            "model": answer.model,
            "text": text,
            "usage": answer.usage,
            "finish_reason": answer.finish_reason,
            "sent": true,
        }),
        || {
            app.output.line(terminal_text(&text));
            if answer.finish_reason == FinishReason::MaxTokens {
                app.output
                    .warn("response stopped at the output token limit");
            }
        },
    );
    Ok(())
}

/// Resolves a configured destination without reading credentials or opening a
/// connection. Preview must work with `allow_provider_requests = false`.
fn destination(settings: &Config, name: &str) -> CliResult<(String, String)> {
    let config = settings
        .providers
        .get(name)
        .filter(|config| config.enabled)
        .ok_or_else(|| CliError::Usage(format!("provider `{name}` is missing or disabled")))?;
    let model = config
        .default_model
        .clone()
        .unwrap_or_else(|| settings.general.default_model.clone());
    Ok((name.to_owned(), model))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_requires_enabled_provider() {
        let settings = Config::from_toml(
            r#"
[providers.local]
kind = "openai_compatible"
base_url = "http://127.0.0.1:1/v1"
default_model = "local-model"
"#,
        )
        .unwrap();
        assert_eq!(
            destination(&settings, "local").unwrap(),
            ("local".into(), "local-model".into())
        );
        assert!(destination(&settings, "missing").is_err());
    }
}
