//! `ohmyhack security audit`.

use crate::app::App;
use crate::cli::{SecurityArgs, SecurityCommand};
use crate::error::CliResult;
use ohmyhack_core::config::IssueSeverity;
use ohmyhack_policy::{ActionCategory, PolicyAction, PolicyDecision, is_sensitive_path};
use ohmyhack_workspace::{ScanOptions, WorkspaceRoot, scan};
use serde_json::json;

/// Dispatches security subcommands.
pub fn execute(app: &App, args: SecurityArgs) -> CliResult<()> {
    match args.command {
        SecurityCommand::Audit => audit(app),
    }
}

fn audit(app: &App) -> CliResult<()> {
    let policy = app.policy()?;
    let root = WorkspaceRoot::open(&app.workspace)?;
    let snapshot = scan(
        &root,
        &ScanOptions {
            include_hidden: true,
            ..ScanOptions::default()
        },
    )?;

    let sensitive: Vec<_> = snapshot
        .files
        .iter()
        .filter(|file| is_sensitive_path(&app.workspace.join(&file.path)))
        .map(|file| file.path.clone())
        .collect();

    let config_findings: Vec<_> = app
        .config
        .validate()
        .into_iter()
        .filter(|issue| {
            issue.field.starts_with("security.") || issue.field.starts_with("providers.")
        })
        .collect();

    let probes = [
        (
            "read workspace file",
            PolicyAction::path("probe", ActionCategory::ReadFile, "README.md"),
        ),
        (
            "write workspace file",
            PolicyAction::path("probe", ActionCategory::WriteFile, "src/new_file.rs"),
        ),
        (
            "read credential file",
            PolicyAction::path("probe", ActionCategory::ReadFile, ".env"),
        ),
        (
            "path traversal",
            PolicyAction::path("probe", ActionCategory::ReadFile, "../outside.txt"),
        ),
        (
            "shell command",
            PolicyAction::command("probe", "/usr/bin/true", vec![]),
        ),
        (
            "network request",
            PolicyAction::network("probe", "https://example.com"),
        ),
    ];

    let probe_results: Vec<_> = probes
        .iter()
        .map(|(label, action)| {
            let decision = policy.evaluate(action);
            let outcome = match &decision {
                PolicyDecision::Allow => "allow",
                PolicyDecision::RequireApproval { .. } => "approval",
                PolicyDecision::Deny { .. } => "deny",
            };
            json!({
                "probe": label,
                "outcome": outcome,
                "reason": decision.reason(),
            })
        })
        .collect();

    let security_warnings = config_findings
        .iter()
        .filter(|issue| issue.severity == IssueSeverity::Warning)
        .count();
    let security_errors = config_findings
        .iter()
        .filter(|issue| issue.severity == IssueSeverity::Error)
        .count();

    app.output.structured(
        &json!({
            "workspace": app.workspace.display().to_string(),
            "policy_mode": policy.mode().as_str(),
            "files_scanned": snapshot.files.len(),
            "scan_truncated": snapshot.truncated,
            "sensitive_paths": sensitive,
            "config_findings": config_findings,
            "probes": probe_results,
        }),
        || {
            app.output.line(format!(
                "workspace: {} ({} files scanned{})",
                app.workspace.display(),
                snapshot.files.len(),
                if snapshot.truncated { ", truncated" } else { "" }
            ));
            app.output
                .line(format!("policy mode: {}", policy.mode().as_str()));

            app.output.title("sensitive paths");
            if sensitive.is_empty() {
                app.output
                    .line("  none detected in the scanned workspace");
            } else {
                for path in &sensitive {
                    app.output
                        .line(format!("  always denied by policy: {path}"));
                }
            }

            app.output.title("configuration security findings");
            if config_findings.is_empty() {
                app.output.line("  none");
            } else {
                for issue in &config_findings {
                    let label = match issue.severity {
                        IssueSeverity::Error => "error",
                        IssueSeverity::Warning => "warning",
                    };
                    app.output
                        .line(format!("  {label}: {}: {}", issue.field, issue.message));
                }
            }

            app.output.title("policy probes");
            for result in &probe_results {
                let reason = result["reason"].as_str().unwrap_or("");
                let outcome = result["outcome"].as_str().unwrap_or("?");
                app.output.line(format!(
                    "  {:<22} {:<10} {}",
                    result["probe"].as_str().unwrap_or("?"),
                    outcome,
                    reason
                ));
            }

            app.output.line("");
            app.output.line(
                "Note: process sandboxing (Landlock/seccomp) and network isolation are Phase 3. \
                 This audit inspects configuration, file classification, and policy decisions only.",
            );
        },
    );

    if security_errors > 0 {
        app.output.warn(format!(
            "{security_errors} configuration error(s) affect security; run `ohmyhack config validate`"
        ));
    } else if security_warnings > 0 {
        app.output.detail(format!(
            "{security_warnings} configuration warning(s) affect security"
        ));
    }

    Ok(())
}
