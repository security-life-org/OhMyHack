//! Scope evaluation and approval validation.
//!
//! `evaluate` answers whether an action is allowed *in principle*. Actions
//! marked [`ActionKind::requires_approval`] still need one valid, single-use
//! token before an executor should proceed. This module never performs the
//! action itself.
//!
//! [`classify_tool`] bridges the agent runtime to the gate: local workspace
//! tools map to [`ActionKind::Observe`], process execution to
//! [`ActionKind::Validate`], and external calls to [`ActionKind::Intrusive`].
//! Local tools carry no host, so they are evaluated against the engagement's
//! scope only when the target parses as a host; otherwise they pass through
//! with [`GateDecision::Allowed`] and remain governed by the policy engine.

use crate::{
    Engagement, EngagementError,
    ledger::ApprovalRecord,
    model::{ActionKind, parse_rfc3339},
    target::RequestTarget,
};
use time::OffsetDateTime;

/// One action an executor intends to take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionRequest {
    /// Intrusiveness classification.
    pub kind: ActionKind,
    /// Concrete host, URL origin, or `host:port` that would be touched.
    pub target: String,
    /// Method, when the action is method-specific.
    pub method: Option<String>,
    /// Short operator description for the audit record.
    pub description: Option<String>,
}

impl ActionRequest {
    /// Builds a request without a method or description.
    #[must_use]
    pub fn new(kind: ActionKind, target: impl Into<String>) -> Self {
        Self {
            kind,
            target: target.into(),
            method: None,
            description: None,
        }
    }

    /// Adds a method.
    #[must_use]
    pub fn with_method(mut self, method: impl Into<String>) -> Self {
        self.method = Some(method.into());
        self
    }

    /// Adds a short description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Validates the request and returns the parsed target.
    pub fn validate(&self) -> Result<RequestTarget, EngagementError> {
        if let Some(method) = &self.method {
            let method = method.trim();
            if method.is_empty()
                || method.len() > 32
                || !method
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            {
                return Err(crate::invalid(
                    "method",
                    "method must contain 1-32 ASCII letters, digits, or hyphens",
                ));
            }
        }
        if let Some(description) = &self.description {
            let description = description.trim();
            if description.is_empty() || description.len() > 500 {
                return Err(crate::invalid(
                    "description",
                    "description must contain between 1 and 500 bytes",
                ));
            }
            if description.chars().any(char::is_control) {
                return Err(crate::invalid(
                    "description",
                    "description cannot contain control characters",
                ));
            }
        }
        RequestTarget::parse(&self.target)
    }
}

/// Gate outcome for a request that passed scope checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateDecision {
    /// Observation is allowed without per-action approval.
    Allowed {
        /// Parsed target used for scope matching.
        target: RequestTarget,
    },
    /// The action is in scope but needs a single-use approval token.
    ApprovalRequired {
        /// Parsed target used for scope matching.
        target: RequestTarget,
    },
}

/// Checks acceptance, time window, exclusions, scope, and action kind.
pub fn evaluate(
    engagement: &Engagement,
    request: &ActionRequest,
    now: OffsetDateTime,
) -> Result<GateDecision, EngagementError> {
    engagement.validate()?;
    if !engagement.is_accepted() {
        return Err(EngagementError::NotAccepted(engagement.id.clone()));
    }
    if now < engagement.not_before || now > engagement.not_after {
        return Err(EngagementError::OutsideWindow);
    }
    let target = request.validate()?;
    if engagement
        .exclusions
        .iter()
        .any(|entry| entry.matches_host(target.host()))
    {
        return Err(EngagementError::Excluded(request.target.clone()));
    }
    if !engagement
        .targets
        .iter()
        .any(|entry| entry.matches_host(target.host()))
    {
        return Err(EngagementError::OutOfScope(request.target.clone()));
    }
    if !engagement.allowed_actions.contains(&request.kind) {
        return Err(EngagementError::ActionNotAllowed(
            request.kind.as_str().into(),
        ));
    }
    if request.kind.requires_approval() {
        Ok(GateDecision::ApprovalRequired { target })
    } else {
        Ok(GateDecision::Allowed { target })
    }
}

/// Maps an agent tool call to an engagement action kind.
///
/// Local workspace tools (`read_file`, `list_directory`, `inspect_project`,
/// `search_files`, `search_symbols`, `find_references`, `git_status`,
/// `git_diff`) are [`ActionKind::Observe`]. Process execution (`run_shell`,
/// `run_tests`) and file mutation (`write_file`, `edit_file`, `delete_file`)
/// are [`ActionKind::Validate`]. External calls (`mcp_call`) are
/// [`ActionKind::Intrusive`].
///
/// Unknown tools map to [`ActionKind::Intrusive`] so the gate fails toward
/// requiring approval rather than silently permitting a novel capability.
#[must_use]
pub fn classify_tool(tool: &str) -> ActionKind {
    match tool {
        "read_file" | "list_directory" | "inspect_project" | "search_files" | "search_symbols"
        | "find_references" | "git_status" | "git_diff" => ActionKind::Observe,
        "run_shell" | "run_tests" | "write_file" | "edit_file" | "delete_file" => {
            ActionKind::Validate
        }
        "mcp_call" => ActionKind::Intrusive,
        _ => ActionKind::Intrusive,
    }
}

/// Confirms that an approval token covers this exact request and is unused.
pub fn validate_approval(
    approval: &ApprovalRecord,
    engagement: &Engagement,
    request: &ActionRequest,
    now: OffsetDateTime,
) -> Result<(), EngagementError> {
    let reject = |reason: &str| -> Result<(), EngagementError> {
        Err(EngagementError::InvalidApproval(
            approval.token.clone(),
            reason.to_owned(),
        ))
    };
    if approval.engagement != engagement.id {
        return reject("approval belongs to a different engagement");
    }
    if approval.kind != request.kind {
        return reject("approval is for a different action kind");
    }
    if approval.used {
        return reject("approval was already used");
    }
    if approval.revoked {
        return reject("approval was revoked");
    }
    let approved_target = RequestTarget::parse(&approval.target)?;
    let requested_target = request.validate()?;
    if approved_target != requested_target {
        return reject("approval is for a different target or origin");
    }
    let approved_method = approval.method.as_deref().map(str::to_ascii_uppercase);
    let requested_method = request.method.as_deref().map(str::to_ascii_uppercase);
    if approved_method != requested_method {
        return reject("approval is for a different method");
    }
    let expires_at = parse_rfc3339(&approval.expires_at)?;
    if now >= expires_at {
        return reject("approval has expired");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        SCHEMA_VERSION, Target, TargetKind, model::parse_rfc3339, target::TargetKind as Kind,
    };

    fn accepted() -> Engagement {
        let mut engagement = Engagement {
            schema: SCHEMA_VERSION,
            id: "lab-a".into(),
            name: "Lab A".into(),
            authorization_ref: "LAB-1".into(),
            operator: "operator".into(),
            not_before: parse_rfc3339("2026-01-01T00:00:00Z").unwrap(),
            not_after: parse_rfc3339("2026-01-31T00:00:00Z").unwrap(),
            allowed_actions: vec![ActionKind::Observe, ActionKind::Validate],
            targets: vec![
                Target::parse(Kind::Domain, "lab.example.com").unwrap(),
                Target::parse(Kind::Cidr, "10.10.0.0/24").unwrap(),
            ],
            exclusions: vec![Target::parse(Kind::Domain, "prod.example.com").unwrap()],
            data_handling: "Isolated lab only.".into(),
            stop_criteria: "Stop on unexpected traffic.".into(),
            emergency_contact: "lab@example.com".into(),
            acceptance: None,
        };
        engagement
            .accept("operator", parse_rfc3339("2026-01-01T00:00:00Z").unwrap())
            .unwrap();
        engagement
    }

    fn now() -> OffsetDateTime {
        parse_rfc3339("2026-01-15T12:00:00Z").unwrap()
    }

    #[test]
    fn observation_is_allowed_and_validation_needs_approval() {
        let engagement = accepted();
        let observe = ActionRequest::new(ActionKind::Observe, "https://lab.example.com");
        assert!(matches!(
            evaluate(&engagement, &observe, now()),
            Ok(GateDecision::Allowed { .. })
        ));
        let validate = ActionRequest::new(ActionKind::Validate, "lab.example.com:443");
        assert!(matches!(
            evaluate(&engagement, &validate, now()),
            Ok(GateDecision::ApprovalRequired { .. })
        ));
    }

    #[test]
    fn exclusions_win_and_unaccepted_engagements_are_inert() {
        let mut engagement = accepted();
        let excluded = ActionRequest::new(ActionKind::Observe, "prod.example.com");
        assert!(matches!(
            evaluate(&engagement, &excluded, now()),
            Err(EngagementError::Excluded(_))
        ));
        engagement.acceptance = None;
        assert!(matches!(
            evaluate(&engagement, &excluded, now()),
            Err(EngagementError::NotAccepted(_))
        ));
    }

    #[test]
    fn outside_scope_window_and_action_kind_are_denied() {
        let engagement = accepted();
        let out_of_scope = ActionRequest::new(ActionKind::Observe, "other.example.com");
        assert!(matches!(
            evaluate(&engagement, &out_of_scope, now()),
            Err(EngagementError::OutOfScope(_))
        ));
        let late = parse_rfc3339("2026-02-01T00:00:00Z").unwrap();
        assert!(matches!(
            evaluate(&engagement, &out_of_scope, late),
            Err(EngagementError::OutsideWindow)
        ));
        let intrusive = ActionRequest::new(ActionKind::Intrusive, "10.10.0.5");
        assert!(matches!(
            evaluate(&engagement, &intrusive, now()),
            Err(EngagementError::ActionNotAllowed(_))
        ));
    }

    #[test]
    fn approval_is_bound_to_engagement_target_and_method() {
        let engagement = accepted();
        let request =
            ActionRequest::new(ActionKind::Validate, "https://lab.example.com").with_method("GET");
        let approval = ApprovalRecord {
            token: "t".into(),
            engagement: "lab-a".into(),
            kind: ActionKind::Validate,
            target: "https://lab.example.com".into(),
            method: Some("GET".into()),
            granted_at: "2026-01-15T11:00:00Z".into(),
            expires_at: "2026-01-15T13:00:00Z".into(),
            used: false,
            revoked: false,
        };
        validate_approval(&approval, &engagement, &request, now()).unwrap();

        let mut wrong_method = approval.clone();
        wrong_method.method = Some("POST".into());
        assert!(validate_approval(&wrong_method, &engagement, &request, now()).is_err());

        let mut expired = approval.clone();
        expired.expires_at = "2026-01-15T11:30:00Z".into();
        assert!(validate_approval(&expired, &engagement, &request, now()).is_err());

        let mut used = approval;
        used.used = true;
        assert!(validate_approval(&used, &engagement, &request, now()).is_err());
    }

    #[test]
    fn target_kind_import_matches() {
        assert_eq!(
            Target::parse(TargetKind::Ip, "10.0.0.1").unwrap().kind,
            Kind::Ip
        );
    }
}
