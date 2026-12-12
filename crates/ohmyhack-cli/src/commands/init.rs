//! `ohmyhack init`.

use crate::app::App;
use crate::cli::InitArgs;
use crate::error::CliResult;
use ohmyhack_core::config::{DEFAULT_CONFIG_TEMPLATE, write_template};
use serde_json::json;

/// Writes the default configuration template.
pub fn execute(app: &App, args: InitArgs) -> CliResult<()> {
    let path = app.resolved_config_path();

    if args.dry_run {
        app.output.structured(
            &json!({
                "path": path.display().to_string(),
                "template": DEFAULT_CONFIG_TEMPLATE,
                "written": false
            }),
            || {
                app.output.line(format!("# would write {}", path.display()));
                print!("{DEFAULT_CONFIG_TEMPLATE}");
            },
        );
        return Ok(());
    }

    write_template(&path, args.force)?;

    app.output.structured(
        &json!({
            "path": path.display().to_string(),
            "written": true,
            "secrets_in_file": false,
            "api_keys": "read from environment variables only"
        }),
        || {
            app.output.line(ohmyhack_tui::brand::banner());
            app.output
                .line(format!("wrote configuration to {}", path.display()));
            app.output.line(
                "API keys are not stored in this file; export ANTHROPIC_API_KEY / \
                 OPENAI_API_KEY / GEMINI_API_KEY in your shell.",
            );
        },
    );
    Ok(())
}
