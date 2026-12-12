//! Command implementations.

pub mod config;
pub mod doctor;
pub mod engagement;
pub mod init;
pub mod model;
pub mod plan;
pub mod provider;
pub mod run;
mod search;
pub mod security;
pub mod session;
pub mod tools;
pub mod workflow;

use crate::app::App;
use crate::cli::{Command, ConfigCommand};
use crate::error::CliResult;

/// Dispatches one parsed command.
pub async fn dispatch(app: App, command: Command) -> CliResult<()> {
    match command {
        Command::Init(args) => init::execute(&app, args),
        Command::Chat => run::chat_agent(&app).await,
        Command::Run(args) => run::execute(&app, args).await,
        Command::Search { keyword } => search::execute(&app, &keyword),
        Command::Plan {
            profile,
            objective,
            scope,
            prompt,
        } => plan::execute(&app, profile, objective, scope, prompt),
        Command::Workflow(args) => workflow::execute(&app, args).await,
        Command::Engagement(args) => engagement::execute(&app, args),
        Command::Findings(args) => crate::findings::run(args, app.output.json, app.output.quiet),
        Command::Doctor => doctor::execute(&app),
        Command::Provider(args) => provider::execute(&app, args).await,
        Command::Model(args) => model::execute(&app, args),
        Command::Config(args) => match args.command {
            ConfigCommand::Path => config::path(&app),
            ConfigCommand::Show => config::show(&app),
            ConfigCommand::Validate => config::validate(&app),
            ConfigCommand::SetPolicy { mode } => config::set_policy(&app, mode),
            ConfigCommand::Template => config::template(&app),
        },
        Command::Session(args) => session::execute(&app, args).await,
        Command::Tools(args) => tools::execute(&app, args),
        Command::Security(args) => security::execute(&app, args),
    }
}
