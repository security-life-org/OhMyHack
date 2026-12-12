//! Command-line grammar.
//!
//! The grammar is intentionally explicit: every destructive or networked
//! capability is a named subcommand, never a positional surprise.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

/// Security-conscious coding harness.
#[derive(Debug, Parser)]
#[command(
    name = "ohmyhack",
    version,
    about = "Security-conscious agentic coding harness",
    long_about = "ohmyhack is a security-conscious agentic coding harness.\n\
                  Phase 0 ships configuration, workspace intelligence, a policy engine, \
                  a tool registry, and a TUI shell. The model/tool loop lands in Phase 1.",
    propagate_version = true
)]
pub struct Cli {
    /// Configuration file to load (defaults to the standard location).
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Workspace directory (defaults to the current directory).
    #[arg(long, global = true, value_name = "PATH")]
    pub workspace: Option<PathBuf>,

    /// Emit machine-readable JSON.
    #[arg(long, global = true)]
    pub json: bool,

    /// Suppress human-readable output.
    #[arg(long, global = true, conflicts_with = "json")]
    pub quiet: bool,

    /// Emit extra diagnostics on stderr.
    #[arg(long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Available commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Write the default configuration file.
    Init(InitArgs),
    /// Start the interactive terminal interface.
    Chat,
    /// Prepare a run and exercise the real context path.
    Run(RunArgs),
    /// Find workspace paths by keyword without contacting a provider.
    Search { keyword: String },
    /// Review and export explicitly selected defensive findings.
    Findings(crate::findings::FindingsArgs),
    /// Show an offline assessment plan; never executes a stage.
    Plan {
        #[arg(value_enum)]
        profile: crate::commands::plan::Profile,
        /// Operator objective to include in the planning brief.
        #[arg(long)]
        objective: Option<String>,
        /// Authorized scope to include in the planning brief.
        #[arg(long)]
        scope: Option<String>,
        /// Include the exact model-facing prompt (still not sent).
        #[arg(long)]
        prompt: bool,
    },
    /// Preview or send an assessment workflow prompt after approval.
    Workflow(WorkflowArgs),
    /// Manage authorized engagements, per-action approvals, and the audit ledger.
    Engagement(EngagementArgs),
    /// Inspect environment, configuration, and workspace readiness.
    Doctor,
    /// Manage provider configuration.
    Provider(ProviderArgs),
    /// Inspect and change model defaults.
    Model(ModelArgs),
    /// Inspect and validate configuration.
    Config(ConfigArgs),
    /// Inspect persisted sessions.
    Session(SessionArgs),
    /// Inspect the built-in tool catalog.
    Tools(ToolsArgs),
    /// Security posture commands.
    Security(SecurityArgs),
}

/// `workflow` arguments.
#[derive(Debug, Args)]
pub struct WorkflowArgs {
    #[command(subcommand)]
    pub command: WorkflowCommand,
}

/// Workflow subcommands.
#[derive(Debug, Subcommand)]
pub enum WorkflowCommand {
    /// List every assessment workflow.
    List,
    /// Render one workflow and its model-facing prompt locally.
    Show {
        #[arg(value_enum)]
        profile: crate::commands::plan::Profile,
        /// Operator objective to include in the prompt.
        #[arg(long)]
        objective: Option<String>,
        /// Authorized scope to include in the prompt.
        #[arg(long)]
        scope: Option<String>,
    },
    /// Preview or send one workflow prompt to the configured provider.
    Run {
        #[arg(value_enum)]
        profile: crate::commands::plan::Profile,
        /// Operator objective for this workflow.
        #[arg(long)]
        objective: String,
        /// Authorized scope for this workflow.
        #[arg(long)]
        scope: Option<String>,
        /// Show the destination and complete prompt without sending.
        #[arg(long, conflicts_with = "confirm")]
        preview: bool,
        /// Require an interactive `yes` before sending this exact prompt.
        #[arg(long, conflicts_with = "preview")]
        confirm: bool,
        /// Provider override for this workflow request.
        #[arg(long)]
        provider: Option<String>,
    },
}

/// `engagement` arguments.
#[derive(Debug, Args)]
pub struct EngagementArgs {
    #[command(subcommand)]
    pub command: EngagementCommand,
}

/// Engagement subcommands.
#[derive(Debug, Subcommand)]
pub enum EngagementCommand {
    /// Create an inert engagement definition; nothing is authorized until it is accepted.
    Init(EngagementInitArgs),
    /// List engagement definitions.
    List,
    /// Show one engagement, its scope, and its acceptance hash.
    Show {
        /// Engagement id.
        id: String,
    },
    /// Review and accept the exact engagement statement (interactive).
    Accept {
        /// Engagement id.
        id: String,
    },
    /// Grant one single-use approval for an in-scope action (interactive).
    Approve(EngagementApproveArgs),
    /// Revoke an unused approval token.
    Revoke {
        /// Engagement id.
        id: String,
        /// Approval token to revoke.
        token: String,
    },
    /// Evaluate an action against acceptance, scope, and approval. Never executes it.
    Check(EngagementCheckArgs),
    /// Show and verify the append-only audit ledger.
    Log {
        /// Maximum number of newest entries to display.
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Print an explicit chain verification result.
        #[arg(long)]
        verify: bool,
    },
}

/// `engagement init` arguments.
#[derive(Debug, Args)]
pub struct EngagementInitArgs {
    /// Stable lowercase slug used as the file name.
    #[arg(long)]
    pub id: String,
    /// Human-readable engagement name.
    #[arg(long)]
    pub name: String,
    /// Signed authorization or statement-of-work reference.
    #[arg(long)]
    pub authorization_ref: String,
    /// Accountable operator.
    #[arg(long)]
    pub operator: String,
    /// Authorized window start in RFC 3339 UTC.
    #[arg(long)]
    pub not_before: String,
    /// Authorized window end in RFC 3339 UTC.
    #[arg(long)]
    pub not_after: String,
    /// How evidence and collected data must be handled.
    #[arg(long)]
    pub data_handling: String,
    /// Conditions that stop the engagement.
    #[arg(long)]
    pub stop_criteria: String,
    /// Emergency contact for the engagement.
    #[arg(long)]
    pub emergency_contact: String,
    /// Authorized scope entry, repeatable: domain:VALUE, ip:VALUE, or cidr:VALUE.
    #[arg(long = "target", value_name = "KIND:VALUE")]
    pub targets: Vec<String>,
    /// Exclusion, repeatable: domain:VALUE, ip:VALUE, or cidr:VALUE. Exclusions always win.
    #[arg(long = "exclude", value_name = "KIND:VALUE")]
    pub exclusions: Vec<String>,
    /// Allowed action kind, repeatable. Defaults to observe only.
    #[arg(long = "allow", value_enum)]
    pub allowed: Vec<ActionArg>,
    /// Replace an existing definition with the same id.
    #[arg(long)]
    pub force: bool,
}

/// `engagement approve` arguments.
#[derive(Debug, Args)]
pub struct EngagementApproveArgs {
    /// Engagement id.
    pub id: String,
    /// Intrusiveness classification for this action.
    #[arg(long, value_enum)]
    pub kind: ActionArg,
    /// Concrete target: URL, host:port, IP, or host name.
    #[arg(long)]
    pub target: String,
    /// Method this approval is bound to, if any.
    #[arg(long)]
    pub method: Option<String>,
    /// Short description recorded in the audit ledger.
    #[arg(long)]
    pub description: Option<String>,
    /// Approval lifetime in seconds (60-3600).
    #[arg(long, default_value_t = 900, value_name = "SECONDS")]
    pub ttl: u64,
}

/// `engagement check` arguments.
#[derive(Debug, Args)]
pub struct EngagementCheckArgs {
    /// Engagement id.
    pub id: String,
    /// Intrusiveness classification for this action.
    #[arg(long, value_enum)]
    pub kind: ActionArg,
    /// Concrete target: URL, host:port, IP, or host name.
    #[arg(long)]
    pub target: String,
    /// Method this action would use.
    #[arg(long)]
    pub method: Option<String>,
    /// Short description recorded in the audit ledger.
    #[arg(long)]
    pub description: Option<String>,
    /// Single-use approval token for validate or intrusive actions.
    #[arg(long)]
    pub approval: Option<String>,
}

/// Action kind accepted on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ActionArg {
    /// Passive or minimally intrusive observation.
    Observe,
    /// Non-destructive validation.
    Validate,
    /// Potentially disruptive action in an isolated, authorized scope.
    Intrusive,
}

impl From<ActionArg> for ohmyhack_engagement::ActionKind {
    fn from(value: ActionArg) -> Self {
        match value {
            ActionArg::Observe => Self::Observe,
            ActionArg::Validate => Self::Validate,
            ActionArg::Intrusive => Self::Intrusive,
        }
    }
}

/// `init` arguments.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// Overwrite an existing configuration file.
    #[arg(long)]
    pub force: bool,
    /// Print the configuration path without writing anything.
    #[arg(long)]
    pub dry_run: bool,
}

/// `run` arguments.
#[derive(Debug, Args)]
pub struct RunArgs {
    /// Prompt to send to the agent.
    pub prompt: Vec<String>,
    /// Continue an existing session instead of starting a new one.
    #[arg(long, value_name = "ID")]
    pub session: Option<String>,
    /// Send only the prompt to the selected provider.
    #[arg(long, conflicts_with_all = ["show_context", "session"])]
    pub live: bool,
    /// Override the default provider for this live run.
    #[arg(long, requires = "live")]
    pub provider: Option<String>,
    /// Explicitly send this workspace-relative text file to the provider (repeatable).
    #[arg(long = "file", requires = "live", value_name = "PATH")]
    pub files: Vec<PathBuf>,
    /// Show the live prompt and attachments locally without sending a request.
    #[arg(long, requires = "live")]
    pub preview: bool,
    /// Preview the request and require confirmation before sending that same snapshot.
    #[arg(long, requires = "live", conflicts_with_all = ["preview", "json", "quiet"])]
    pub confirm: bool,
    /// Explicitly allow scripts to send selected files without an interactive preview.
    #[arg(long, requires_all = ["live", "files"], conflicts_with_all = ["preview", "confirm"])]
    pub approve_files: bool,
    /// Save and replay text-only conversation history from this private local file.
    #[arg(long, requires = "live", conflicts_with_all = ["files", "preview"], value_name = "PATH")]
    pub history: Option<PathBuf>,
    /// Print the assembled context without contacting a provider.
    #[arg(long)]
    pub show_context: bool,
}

/// `provider` arguments.
#[derive(Debug, Args)]
pub struct ProviderArgs {
    #[command(subcommand)]
    pub command: ProviderCommand,
}

/// Provider subcommands.
#[derive(Debug, Subcommand)]
pub enum ProviderCommand {
    /// List configured providers.
    List,
    /// Show one provider without revealing credentials.
    Show { name: String },
    /// Test provider connectivity (fails closed in Phase 0).
    Test { name: String },
}

/// `model` arguments.
#[derive(Debug, Args)]
pub struct ModelArgs {
    #[command(subcommand)]
    pub command: ModelCommand,
}

/// Model subcommands.
#[derive(Debug, Subcommand)]
pub enum ModelCommand {
    /// List configured models.
    List,
    /// Set the default model.
    Set { model: String },
}

/// `config` arguments.
#[derive(Debug, Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: ConfigCommand,
}

/// Configuration subcommands.
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print the resolved configuration path.
    Path,
    /// Print the effective configuration as TOML.
    Show,
    /// Validate the configuration.
    Validate,
    /// Set the security policy mode.
    SetPolicy { mode: PolicyModeArg },
    /// Print the default configuration template.
    Template,
}

/// Policy modes accepted by `config set-policy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PolicyModeArg {
    ReadOnly,
    Interactive,
    AutoApprove,
}

/// `session` arguments.
#[derive(Debug, Args)]
pub struct SessionArgs {
    #[command(subcommand)]
    pub command: SessionCommand,
}

/// Session subcommands.
#[derive(Debug, Subcommand)]
pub enum SessionCommand {
    /// List sessions.
    List {
        /// Maximum number of sessions to show.
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Show one session and its messages.
    Show { id: String },
}

/// `tools` arguments.
#[derive(Debug, Args)]
pub struct ToolsArgs {
    #[command(subcommand)]
    pub command: ToolsCommand,
}

/// Tool subcommands.
#[derive(Debug, Subcommand)]
pub enum ToolsCommand {
    /// List every registered tool.
    List,
    /// Show one tool definition.
    Info { name: String },
}

/// `security` arguments.
#[derive(Debug, Args)]
pub struct SecurityArgs {
    #[command(subcommand)]
    pub command: SecurityCommand,
}

/// Security subcommands.
#[derive(Debug, Subcommand)]
pub enum SecurityCommand {
    /// Audit configuration and workspace exposure.
    Audit,
}
