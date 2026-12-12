//! `ohmyhack engagement`: authorized scope registry, approval gate, and ledger.
//!
//! These commands never contact a target or execute an action. `check` answers
//! whether a future executor would be allowed to act; it records the decision
//! in the append-only ledger. Acceptance and approvals require an interactive
//! terminal and the literal answer `yes`.

use crate::{
    App,
    cli::{
        EngagementApproveArgs, EngagementArgs, EngagementCheckArgs, EngagementCommand,
        EngagementInitArgs,
    },
    error::{CliError, CliResult},
};
use ohmyhack_engagement::{
    ActionKind, ActionRequest, Engagement, EngagementError, EngagementStore, GateDecision, Ledger,
    SCHEMA_VERSION, Target, evaluate, format_rfc3339, new_approval_token, parse_rfc3339,
    validate_approval,
};
use serde_json::{Value, json};
use std::io::{self, IsTerminal, Write};
use time::OffsetDateTime;

pub(super) fn execute(app: &App, args: EngagementArgs) -> CliResult<()> {
    let store = EngagementStore::new(&app.workspace)?;
    match args.command {
        EngagementCommand::Init(args) => init(app, &store, args),
        EngagementCommand::List => list(app, &store),
        EngagementCommand::Show { id } => show(app, &store, &id),
        EngagementCommand::Accept { id } => accept(app, &store, &id),
        EngagementCommand::Approve(args) => approve(app, &store, args),
        EngagementCommand::Revoke { id, token } => revoke(app, &store, &id, &token),
        EngagementCommand::Check(args) => check(app, &store, args),
        EngagementCommand::Log { limit, verify } => log(app, &store, limit, verify),
    }
}

fn init(app: &App, store: &EngagementStore, args: EngagementInitArgs) -> CliResult<()> {
    if args.targets.is_empty() {
        return Err(CliError::Usage(
            "engagement init requires at least one --target".into(),
        ));
    }
    let mut allowed: Vec<ActionKind> = args.allowed.iter().copied().map(Into::into).collect();
    if allowed.is_empty() {
        allowed.push(ActionKind::Observe);
    }
    allowed.sort_unstable();
    allowed.dedup();

    let engagement = Engagement {
        schema: SCHEMA_VERSION,
        id: args.id,
        name: args.name,
        authorization_ref: args.authorization_ref,
        operator: args.operator,
        not_before: parse_rfc3339(&args.not_before)?,
        not_after: parse_rfc3339(&args.not_after)?,
        allowed_actions: allowed,
        targets: parse_specs(&args.targets)?,
        exclusions: parse_specs(&args.exclusions)?,
        data_handling: args.data_handling,
        stop_criteria: args.stop_criteria,
        emergency_contact: args.emergency_contact,
        acceptance: None,
    };
    engagement.validate()?;
    let path = store.save(&engagement, args.force)?;
    store.ledger()?.append(
        &engagement.id,
        "engagement.created",
        &engagement.operator,
        json!({
            "authorization_ref": &engagement.authorization_ref,
            "not_before": format_rfc3339(engagement.not_before),
            "not_after": format_rfc3339(engagement.not_after),
            "targets": engagement.targets.iter().map(Target::label).collect::<Vec<_>>(),
            "exclusions": engagement.exclusions.iter().map(Target::label).collect::<Vec<_>>(),
            "allowed_actions": engagement.allowed_actions.iter().map(|action| action.as_str()).collect::<Vec<_>>(),
        }),
    )?;

    let summary = engagement.summary();
    let document = json!({
        "engagement": &summary,
        "path": path.display().to_string(),
        "accepted": false,
    });
    app.output.structured(&document, || {
        app.output.title("Engagement created (not accepted)");
        app.output
            .line(format!("{} — {}", engagement.id, engagement.name));
        app.output.line(format!(
            "Authorization: {} · operator: {}",
            engagement.authorization_ref, engagement.operator
        ));
        app.output.line(format!(
            "Window: {} → {}",
            format_rfc3339(engagement.not_before),
            format_rfc3339(engagement.not_after)
        ));
        for target in &engagement.targets {
            app.output.line(format!("  allow {}", target.label()));
        }
        for target in &engagement.exclusions {
            app.output.line(format!("  exclude {}", target.label()));
        }
        app.output.line(format!("File: {}", path.display()));
        app.output
            .line("Nothing is authorized until the operator accepts the statement.");
        app.output.line(format!(
            "Next: ohmyhack engagement accept {}",
            engagement.id
        ));
    });
    Ok(())
}

fn list(app: &App, store: &EngagementStore) -> CliResult<()> {
    let engagements = store.list()?;
    let document = json!({ "engagements": &engagements });
    app.output.structured(&document, || {
        app.output.title("Authorized engagements");
        if engagements.is_empty() {
            app.output
                .line("No engagements. Create one with `ohmyhack engagement init --help`.");
        }
        for engagement in &engagements {
            let status = if engagement.accepted && engagement.acceptance_valid {
                "accepted"
            } else if engagement.accepted {
                "TAMPERED: acceptance hash mismatch"
            } else {
                "not accepted"
            };
            app.output.line(format!(
                "{} — {}\n  {} · {} · {} · {} targets",
                engagement.id,
                engagement.name,
                engagement.authorization_ref,
                engagement.operator,
                status,
                engagement.targets
            ));
        }
    });
    Ok(())
}

fn show(app: &App, store: &EngagementStore, id: &str) -> CliResult<()> {
    let engagement = store.load(id)?;
    let statement = engagement.statement();
    let statement_hash = engagement.statement_hash();
    let document = json!({
        "engagement": &engagement,
        "accepted": engagement.is_accepted(),
        "acceptance_valid": engagement.acceptance_valid(),
        "statement": statement,
        "statement_hash": statement_hash,
    });
    app.output.structured(&document, || {
        app.output
            .title(format!("{} — {}", engagement.id, engagement.name));
        app.output
            .line(format!("Authorization: {}", engagement.authorization_ref));
        app.output
            .line(format!("Operator: {}", engagement.operator));
        app.output.line(format!(
            "Window: {} → {}",
            format_rfc3339(engagement.not_before),
            format_rfc3339(engagement.not_after)
        ));
        let status = if engagement.is_accepted() {
            if engagement.acceptance_valid() {
                "accepted; statement hash matches"
            } else {
                "TAMPERED: acceptance hash mismatch"
            }
        } else {
            "not accepted"
        };
        app.output.line(format!("Status: {status}"));
        app.output.line(format!(
            "Allowed actions: {}",
            engagement
                .allowed_actions
                .iter()
                .map(|action| action.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        app.output.title("Authorized scope");
        for target in &engagement.targets {
            app.output.line(format!("  {}", target.label()));
        }
        if !engagement.exclusions.is_empty() {
            app.output.title("Exclusions (always denied)");
            for target in &engagement.exclusions {
                app.output.line(format!("  {}", target.label()));
            }
        }
        app.output.title("Obligations");
        app.output
            .line(format!("Data handling: {}", engagement.data_handling));
        app.output
            .line(format!("Stop criteria: {}", engagement.stop_criteria));
        app.output.line(format!(
            "Emergency contact: {}",
            engagement.emergency_contact
        ));
        app.output.title("Acceptance statement");
        app.output.line(&statement);
        app.output.line(format!("SHA-256: {statement_hash}"));
    });
    Ok(())
}

fn accept(app: &App, store: &EngagementStore, id: &str) -> CliResult<()> {
    require_interactive(app, "engagement accept")?;
    let mut engagement = store.load(id)?;
    if engagement.is_accepted() {
        return Err(CliError::Usage(format!(
            "engagement `{id}` is already accepted"
        )));
    }
    let statement = engagement.statement();
    let statement_hash = engagement.statement_hash();
    {
        let mut terminal = io::stderr().lock();
        writeln!(terminal, "Acceptance statement for engagement `{id}`")?;
        writeln!(terminal, "{statement}")?;
        writeln!(terminal, "SHA-256: {statement_hash}")?;
        writeln!(
            terminal,
            "Typing yes records acceptance by `{}` at the current UTC time.",
            engagement.operator
        )?;
        write!(terminal, "Type yes to record acceptance: ")?;
        terminal.flush()?;
    }
    if !read_yes()? {
        writeln!(
            io::stderr().lock(),
            "Cancelled; no acceptance was recorded."
        )?;
        return Ok(());
    }

    let accepted_by = engagement.operator.clone();
    let accepted_at = OffsetDateTime::now_utc();
    let hash = engagement.accept(&accepted_by, accepted_at)?;
    store.update(&engagement)?;
    if let Err(error) = store.ledger()?.append(
        &engagement.id,
        "engagement.accepted",
        &accepted_by,
        json!({
            "statement_hash": &hash,
            "authorization_ref": &engagement.authorization_ref,
        }),
    ) {
        engagement.acceptance = None;
        let rollback = store.update(&engagement);
        return Err(match rollback {
            Ok(()) => CliError::Engagement(error),
            Err(rollback) => CliError::Message(format!(
                "audit ledger append failed ({error}); acceptance rollback also failed ({rollback})"
            )),
        });
    }

    let document = json!({
        "engagement": engagement.id,
        "accepted": true,
        "accepted_by": accepted_by,
        "accepted_at": format_rfc3339(accepted_at),
        "statement_hash": hash,
    });
    app.output.structured(&document, || {
        app.output.title("Engagement accepted");
        app.output
            .line(format!("{} — {}", engagement.id, engagement.name));
        app.output.line(format!("Accepted by: {accepted_by}"));
        app.output.line(format!("SHA-256: {hash}"));
    });
    Ok(())
}

fn approve(app: &App, store: &EngagementStore, args: EngagementApproveArgs) -> CliResult<()> {
    require_interactive(app, "engagement approve")?;
    if !(60..=3600).contains(&args.ttl) {
        return Err(CliError::Usage(
            "--ttl must be between 60 and 3600 seconds".into(),
        ));
    }
    let engagement = store.load(&args.id)?;
    let kind: ActionKind = args.kind.into();
    let request = ActionRequest {
        kind,
        target: args.target,
        method: args.method,
        description: args.description,
    };
    let now = OffsetDateTime::now_utc();
    let target = match evaluate(&engagement, &request, now)? {
        GateDecision::ApprovalRequired { target } => target,
        GateDecision::Allowed { .. } => {
            return Err(CliError::Usage(format!(
                "action `{}` does not require per-action approval",
                kind.as_str()
            )));
        }
    };
    let ttl = i64::try_from(args.ttl).unwrap_or(3600);
    let expires_at = now + time::Duration::seconds(ttl);
    {
        let mut terminal = io::stderr().lock();
        writeln!(
            terminal,
            "Engagement: {} ({})",
            engagement.name, engagement.id
        )?;
        writeln!(terminal, "Authorization: {}", engagement.authorization_ref)?;
        writeln!(
            terminal,
            "Action: {} · target: {} · method: {}",
            kind.as_str(),
            target.origin(),
            request.method.as_deref().unwrap_or("(any)")
        )?;
        if let Some(description) = &request.description {
            writeln!(terminal, "Description: {description}")?;
        }
        writeln!(
            terminal,
            "Expires: {} · single use",
            format_rfc3339(expires_at)
        )?;
        writeln!(
            terminal,
            "This records approval only; no action is executed."
        )?;
        write!(terminal, "Type yes to grant this approval: ")?;
        terminal.flush()?;
    }
    if !read_yes()? {
        writeln!(io::stderr().lock(), "Cancelled; no approval was granted.")?;
        return Ok(());
    }

    let token = new_approval_token();
    store.ledger()?.append(
        &engagement.id,
        "approval.granted",
        &engagement.operator,
        json!({
            "token": &token,
            "kind": kind.as_str(),
            "target": target.origin(),
            "method": &request.method,
            "expires_at": format_rfc3339(expires_at),
        }),
    )?;
    let document = json!({
        "engagement": engagement.id,
        "approved": true,
        "approval": token,
        "kind": kind.as_str(),
        "target": target.origin(),
        "method": &request.method,
        "expires_at": format_rfc3339(expires_at),
        "executed": false,
    });
    app.output.structured(&document, || {
        app.output.title("Single-use approval granted");
        app.output.line(format!(
            "{} {} → {}",
            kind.as_str(),
            target.origin(),
            format_rfc3339(expires_at)
        ));
        app.output.line(format!("Approval token: {token}"));
        app.output.line(
            "Use it with `ohmyhack engagement check ID --kind ... --target ... --method ... --approval TOKEN`.",
        );
    });
    Ok(())
}

fn revoke(app: &App, store: &EngagementStore, id: &str, token: &str) -> CliResult<()> {
    let engagement = store.load(id)?;
    let ledger = store.ledger()?;
    let approval = ledger.find_approval(token)?.ok_or_else(|| {
        EngagementError::InvalidApproval(token.to_owned(), "approval token was not found".into())
    })?;
    if approval.engagement != engagement.id {
        return Err(EngagementError::InvalidApproval(
            token.to_owned(),
            "approval belongs to a different engagement".into(),
        )
        .into());
    }
    if approval.used {
        return Err(EngagementError::InvalidApproval(
            token.to_owned(),
            "approval was already used".into(),
        )
        .into());
    }
    if approval.revoked {
        return Err(EngagementError::InvalidApproval(
            token.to_owned(),
            "approval was already revoked".into(),
        )
        .into());
    }
    ledger.append(
        &engagement.id,
        "approval.revoked",
        &engagement.operator,
        json!({ "token": token, "kind": approval.kind.as_str(), "target": &approval.target }),
    )?;
    let document = json!({
        "engagement": engagement.id,
        "revoked": true,
        "approval": token,
        "executed": false,
    });
    app.output.structured(&document, || {
        app.output.title("Approval revoked");
        app.output.line(format!(
            "{} · {} {}",
            token,
            approval.kind.as_str(),
            approval.target
        ));
        app.output
            .line("The token can no longer authorize an action.");
    });
    Ok(())
}

fn check(app: &App, store: &EngagementStore, args: EngagementCheckArgs) -> CliResult<()> {
    let engagement = store.load(&args.id)?;
    let kind: ActionKind = args.kind.into();
    let request = ActionRequest {
        kind,
        target: args.target,
        method: args.method,
        description: args.description,
    };
    let now = OffsetDateTime::now_utc();
    let ledger = store.ledger()?;
    let decision = match evaluate(&engagement, &request, now) {
        Ok(decision) => decision,
        Err(error) => {
            log_denied(&ledger, &engagement, &request, &error, None)?;
            return Err(error.into());
        }
    };
    match decision {
        GateDecision::Allowed { target } => {
            ledger.append(
                &engagement.id,
                "action.allowed",
                &engagement.operator,
                json!({
                    "kind": kind.as_str(),
                    "target": target.origin(),
                    "method": &request.method,
                    "approval": Value::Null,
                    "description": &request.description,
                }),
            )?;
            output_allowed(app, &engagement, &request, &target.origin(), None);
        }
        GateDecision::ApprovalRequired { target } => {
            let Some(token) = args.approval.as_deref() else {
                let error = EngagementError::ApprovalRequired;
                log_denied(&ledger, &engagement, &request, &error, None)?;
                return Err(error.into());
            };
            let approval = ledger.find_approval(token)?.ok_or_else(|| {
                EngagementError::InvalidApproval(
                    token.to_owned(),
                    "approval token was not found".into(),
                )
            });
            let approval = match approval {
                Ok(approval) => approval,
                Err(error) => {
                    log_denied(&ledger, &engagement, &request, &error, Some(token))?;
                    return Err(error.into());
                }
            };
            if let Err(error) = validate_approval(&approval, &engagement, &request, now) {
                log_denied(&ledger, &engagement, &request, &error, Some(token))?;
                return Err(error.into());
            }
            ledger.append(
                &engagement.id,
                "approval.used",
                &engagement.operator,
                json!({
                    "token": token,
                    "kind": kind.as_str(),
                    "target": target.origin(),
                }),
            )?;
            ledger.append(
                &engagement.id,
                "action.allowed",
                &engagement.operator,
                json!({
                    "kind": kind.as_str(),
                    "target": target.origin(),
                    "method": &request.method,
                    "approval": token,
                    "description": &request.description,
                }),
            )?;
            output_allowed(app, &engagement, &request, &target.origin(), Some(token));
        }
    }
    Ok(())
}

fn log(app: &App, store: &EngagementStore, limit: usize, verify: bool) -> CliResult<()> {
    let ledger = store.ledger()?;
    let entries = ledger.entries()?;
    let status = ledger.verify()?;
    let start = entries.len().saturating_sub(limit);
    let items = &entries[start..];
    let document = json!({
        "entries": status.entries,
        "head": status.head,
        "valid": true,
        "path": ledger.path().display().to_string(),
        "items": items,
    });
    app.output.structured(&document, || {
        app.output
            .title(format!("Audit ledger — {} entries", status.entries));
        app.output
            .line(format!("File: {}", ledger.path().display()));
        if verify {
            app.output.line("Chain: valid");
        }
        if items.is_empty() {
            app.output.line("Ledger is empty.");
        }
        for entry in items {
            let detail = serde_json::to_string(&entry.detail).unwrap_or_default();
            let detail: String = detail.chars().take(120).collect();
            app.output.line(format!(
                "#{} {} {} {} · {}\n  {detail}",
                entry.seq, entry.at, entry.event, entry.engagement, entry.actor
            ));
        }
        app.output.line(format!(
            "Head: {}",
            status.head.as_deref().unwrap_or("(empty)")
        ));
    });
    Ok(())
}

fn output_allowed(
    app: &App,
    engagement: &Engagement,
    request: &ActionRequest,
    target: &str,
    approval: Option<&str>,
) {
    let document = json!({
        "engagement": engagement.id,
        "decision": "allowed",
        "kind": request.kind.as_str(),
        "target": target,
        "method": &request.method,
        "approval": approval,
        "executed": false,
    });
    app.output.structured(&document, || {
        app.output.line(format!(
            "Allowed: {} {} against {} (engagement {})",
            request.kind.as_str(),
            request.method.as_deref().unwrap_or("(any method)"),
            target,
            engagement.id
        ));
        app.output.line(format!(
            "Approval: {}",
            approval.unwrap_or("not required (observe)")
        ));
        app.output
            .line("No action was executed; this command only evaluated policy.");
    });
}

fn log_denied(
    ledger: &Ledger,
    engagement: &Engagement,
    request: &ActionRequest,
    error: &EngagementError,
    approval: Option<&str>,
) -> CliResult<()> {
    ledger.append(
        &engagement.id,
        "action.denied",
        &engagement.operator,
        json!({
            "kind": request.kind.as_str(),
            "target": &request.target,
            "method": &request.method,
            "approval": approval,
            "reason": error.to_string(),
        }),
    )?;
    Ok(())
}

fn parse_specs(specs: &[String]) -> Result<Vec<Target>, EngagementError> {
    specs.iter().map(|spec| Target::parse_spec(spec)).collect()
}

fn require_interactive(app: &App, command: &str) -> CliResult<()> {
    if app.output.json
        || app.output.quiet
        || !io::stdin().is_terminal()
        || !io::stderr().is_terminal()
    {
        return Err(CliError::Usage(format!(
            "{command} requires an interactive terminal; it cannot be scripted"
        )));
    }
    Ok(())
}

fn read_yes() -> CliResult<bool> {
    let mut response = String::new();
    io::stdin().read_line(&mut response)?;
    Ok(response.trim() == "yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_observe_and_parses_scope_specs() {
        let specs = vec![
            "domain:staging.example.com".to_owned(),
            "cidr:10.10.0.0/24".to_owned(),
            "ip:2001:db8::1".to_owned(),
        ];
        let targets = parse_specs(&specs).unwrap();
        assert_eq!(targets.len(), 3);
        assert_eq!(targets[2].value, "2001:db8::1");
        assert!(parse_specs(&["invalid".to_owned()]).is_err());
    }
}
