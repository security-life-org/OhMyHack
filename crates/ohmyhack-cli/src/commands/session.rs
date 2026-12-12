//! `ohmyhack session`.

use crate::app::App;
use crate::cli::{SessionArgs, SessionCommand};
use crate::error::{CliError, CliResult};
use ohmyhack_core::SessionId;
use serde_json::json;

/// Dispatches session subcommands.
pub async fn execute(app: &App, args: SessionArgs) -> CliResult<()> {
    match args.command {
        SessionCommand::List { limit } => list(app, limit).await,
        SessionCommand::Show { id } => show(app, &id).await,
    }
}

fn persistence_note(app: &App) -> &'static str {
    if app.sessions_persist() {
        "sessions are stored in SQLite"
    } else {
        "the sqlite feature is disabled: sessions live in memory and disappear when this process exits"
    }
}

async fn list(app: &App, limit: usize) -> CliResult<()> {
    let store = app.store().await?;
    let sessions = store.list_sessions(limit).await?;
    let note = persistence_note(app);

    app.output.structured(
        &json!({
            "persistence": if app.sessions_persist() { "sqlite" } else { "memory" },
            "note": note,
            "count": sessions.len(),
            "sessions": sessions,
        }),
        || {
            if sessions.is_empty() {
                app.output.line(format!("no sessions ({note})"));
                return;
            }
            for session in &sessions {
                app.output.line(format!(
                    "{:<40} {:<10} {:<12} {}",
                    session.id.as_str(),
                    session.status.as_str(),
                    session.provider,
                    session.workspace_path.display()
                ));
            }
            app.output.line(format!("({note})"));
        },
    );
    Ok(())
}

async fn show(app: &App, id: &str) -> CliResult<()> {
    let store = app.store().await?;
    let session_id = SessionId::from(id);
    let session = store.get_session(&session_id).await?.ok_or_else(|| {
        CliError::Usage(format!(
            "session `{id}` not found ({})",
            persistence_note(app)
        ))
    })?;
    let messages = store.messages(&session_id).await?;
    let events = store.audit_events(&session_id).await?;

    app.output.structured(
        &json!({
            "session": session,
            "messages": messages,
            "audit_events": events,
        }),
        || {
            app.output.line(format!("session: {}", session.id.as_str()));
            app.output
                .line(format!("workspace: {}", session.workspace_path.display()));
            app.output.line(format!(
                "provider: {} / {}",
                session.provider, session.model
            ));
            app.output
                .line(format!("status: {}", session.status.as_str()));
            app.output.title("messages");
            if messages.is_empty() {
                app.output.line("(none)");
            }
            for message in &messages {
                app.output.line(format!(
                    "[{}] {:?}: {}",
                    message.sequence, message.role, message.content
                ));
            }
            app.output.title("audit events");
            if events.is_empty() {
                app.output.line("(none)");
            }
            for event in &events {
                app.output
                    .line(format!("{:?} {}", event.kind, event.payload));
            }
        },
    );
    Ok(())
}
