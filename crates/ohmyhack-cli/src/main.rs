//! CLI entry point.

use clap::Parser;
use ohmyhack_cli::app::App;
use ohmyhack_cli::cli::Cli;
use ohmyhack_cli::commands;
use ohmyhack_cli::error::ExitCode;
use std::process::ExitCode as ProcessExitCode;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ProcessExitCode {
    let cli = Cli::parse();
    let verbose = cli.verbose;
    let json = cli.json;

    init_tracing(verbose);

    match run(cli).await {
        Ok(()) => ExitCode::Success.as_process(),
        Err(error) => {
            let code = error.exit_code();
            if json {
                let payload = serde_json::json!({
                    "error": error.to_string(),
                    "exit_code": code.as_i32(),
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&payload)
                        .unwrap_or_else(|_| "{\"error\":\"unknown\"}".into())
                );
            } else {
                eprintln!("error: {error}");
                if code == ExitCode::NotImplemented {
                    eprintln!(
                        "hint: Phase 0 ships configuration, policy, workspace intelligence, \
                         and context preparation; the model/tool loop lands in Phase 1."
                    );
                }
            }
            code.as_process()
        }
    }
}

async fn run(cli: Cli) -> Result<(), ohmyhack_cli::error::CliError> {
    use ohmyhack_cli::cli::Command;
    let mut cli = cli;
    match cli.command.take().unwrap_or(Command::Chat) {
        Command::Findings(args) => ohmyhack_cli::findings::run(args, cli.json, cli.quiet),
        command => commands::dispatch(App::load(&cli)?, command).await,
    }
}

fn init_tracing(verbose: bool) {
    let default = if verbose { "debug" } else { "warn" };
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(format!("ohmyhack={default}")));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}
