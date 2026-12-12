//! `ohmyhack tools`.

use crate::app::App;
use crate::cli::{ToolsArgs, ToolsCommand};
use crate::error::{CliError, CliResult};
use ohmyhack_tools::builtin_registry;
use serde_json::json;

/// Dispatches tool subcommands.
pub fn execute(app: &App, args: ToolsArgs) -> CliResult<()> {
    match args.command {
        ToolsCommand::List => list(app),
        ToolsCommand::Info { name } => info(app, &name),
    }
}

fn list(app: &App) -> CliResult<()> {
    let registry = builtin_registry().map_err(|error| CliError::Message(error.to_string()))?;
    let tools: Vec<_> = registry
        .list()
        .into_iter()
        .map(|info| {
            json!({
                "name": info.definition.name,
                "category": info.definition.category.as_str(),
                "implemented": info.implemented,
                "timeout_ms": info.definition.timeout_ms,
                "permissions": info.definition.permissions,
                "description": info.definition.description,
            })
        })
        .collect();
    let implemented = registry
        .list()
        .iter()
        .filter(|info| info.implemented)
        .count();

    app.output.structured(
        &json!({
            "count": tools.len(),
            "implemented": implemented,
            "stubs": tools.len() - implemented,
            "tools": tools,
        }),
        || {
            app.output.line(format!(
                "{} tools ({} implemented, {} stubs)",
                tools.len(),
                implemented,
                tools.len() - implemented
            ));
            for tool in registry.list() {
                let state = if tool.implemented { "ready" } else { "stub " };
                app.output.line(format!(
                    "{state} {:<22} {:<11} {}",
                    tool.definition.name,
                    tool.definition.category.as_str(),
                    tool.definition.description
                ));
            }
        },
    );
    Ok(())
}

fn info(app: &App, name: &str) -> CliResult<()> {
    let registry = builtin_registry().map_err(|error| CliError::Message(error.to_string()))?;
    let info = registry
        .list()
        .into_iter()
        .find(|info| info.definition.name == name)
        .ok_or_else(|| CliError::Usage(format!("unknown tool `{name}`")))?;

    app.output.structured(
        &json!({
            "name": info.definition.name,
            "description": info.definition.description,
            "category": info.definition.category.as_str(),
            "implemented": info.implemented,
            "permissions": info.definition.permissions,
            "timeout_ms": info.definition.timeout_ms,
            "max_output_bytes": info.definition.max_output_bytes,
            "input_schema": info.definition.input_schema,
        }),
        || {
            app.output.line(format!("tool: {}", info.definition.name));
            app.output.line(format!(
                "status: {}",
                if info.implemented {
                    "implemented"
                } else {
                    "stub (returns not implemented)"
                }
            ));
            app.output
                .line(format!("category: {}", info.definition.category.as_str()));
            app.output
                .line(format!("description: {}", info.definition.description));
            app.output
                .line(format!("permissions: {:?}", info.definition.permissions));
            app.output.line(format!(
                "timeout: {}",
                info.definition
                    .timeout_ms
                    .map_or_else(|| "registry default".into(), |ms| format!("{ms} ms"))
            ));
            app.output.title("input schema");
            let schema = serde_json::to_string_pretty(&info.definition.input_schema)
                .unwrap_or_else(|_| "{}".into());
            app.output.line(schema);
        },
    );
    Ok(())
}
