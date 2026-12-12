//! Engagement definition, acceptance statement, and summaries.

use crate::{EngagementError, invalid, target::Target};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// Current on-disk schema version.
pub const SCHEMA_VERSION: u32 = 1;

const MAX_TEXT: usize = 2_000;
const MAX_TARGETS: usize = 256;

/// How intrusive an action is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    /// Passive or minimally intrusive observation.
    Observe,
    /// Non-destructive validation of a suspected weakness.
    Validate,
    /// Potentially disruptive action inside an isolated, authorized scope.
    Intrusive,
}

impl ActionKind {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Observe => "observe",
            Self::Validate => "validate",
            Self::Intrusive => "intrusive",
        }
    }

    /// Whether this action needs a single-use operator approval.
    #[must_use]
    pub const fn requires_approval(self) -> bool {
        !matches!(self, Self::Observe)
    }
}

/// Recorded operator acceptance of the exact engagement definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Acceptance {
    /// When acceptance was recorded.
    #[serde(with = "time::serde::rfc3339")]
    pub accepted_at: OffsetDateTime,
    /// Who accepted.
    pub accepted_by: String,
    /// SHA-256 of the canonical statement at acceptance time.
    pub statement_hash: String,
}

/// One authorized engagement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Engagement {
    /// On-disk schema version.
    pub schema: u32,
    /// Stable slug, also the file name.
    pub id: String,
    /// Human-readable engagement name.
    pub name: String,
    /// Reference to the signed authorization or statement of work.
    pub authorization_ref: String,
    /// Operator accountable for the engagement.
    pub operator: String,
    /// Start of the authorized window.
    #[serde(with = "time::serde::rfc3339")]
    pub not_before: OffsetDateTime,
    /// End of the authorized window.
    #[serde(with = "time::serde::rfc3339")]
    pub not_after: OffsetDateTime,
    /// Action kinds the engagement allows.
    #[serde(default)]
    pub allowed_actions: Vec<ActionKind>,
    /// Authorized hosts and networks.
    #[serde(default)]
    pub targets: Vec<Target>,
    /// Hosts and networks that are denied even when inside an authorized range.
    #[serde(default)]
    pub exclusions: Vec<Target>,
    /// How collected data must be handled.
    pub data_handling: String,
    /// Conditions that stop the engagement.
    pub stop_criteria: String,
    /// Who to contact in an emergency.
    pub emergency_contact: String,
    /// Present only after the operator accepts the statement.
    #[serde(default)]
    pub acceptance: Option<Acceptance>,
}

impl Engagement {
    /// Validates every field and the recorded acceptance hash.
    pub fn validate(&self) -> Result<(), EngagementError> {
        if self.schema != SCHEMA_VERSION {
            return Err(invalid(
                "schema",
                format!("expected schema {SCHEMA_VERSION}, found {}", self.schema),
            ));
        }
        validate_id(&self.id)?;
        validate_text("name", &self.name, 200)?;
        validate_text("authorization_ref", &self.authorization_ref, 200)?;
        validate_text("operator", &self.operator, 100)?;
        validate_text("data_handling", &self.data_handling, MAX_TEXT)?;
        validate_text("stop_criteria", &self.stop_criteria, MAX_TEXT)?;
        validate_text("emergency_contact", &self.emergency_contact, 500)?;

        if self.not_before >= self.not_after {
            return Err(invalid(
                "not_after",
                "the authorized window must end after it starts",
            ));
        }
        if self.not_after - self.not_before > time::Duration::days(366) {
            return Err(invalid(
                "not_after",
                "the authorized window cannot exceed 366 days",
            ));
        }
        if self.targets.is_empty() {
            return Err(invalid(
                "targets",
                "at least one authorized target is required",
            ));
        }
        if self.targets.len() > MAX_TARGETS || self.exclusions.len() > MAX_TARGETS {
            return Err(invalid(
                "targets",
                format!("at most {MAX_TARGETS} targets and exclusions are supported"),
            ));
        }
        let mut seen = BTreeSet::new();
        for target in &self.targets {
            let normalized = Target::parse(target.kind, &target.value)?;
            if !seen.insert((normalized.kind, normalized.value.clone())) {
                return Err(invalid(
                    "targets",
                    format!("duplicate scope entry `{}`", target.label()),
                ));
            }
        }
        let mut seen = BTreeSet::new();
        for target in &self.exclusions {
            let normalized = Target::parse(target.kind, &target.value)?;
            if !seen.insert((normalized.kind, normalized.value.clone())) {
                return Err(invalid(
                    "exclusions",
                    format!("duplicate exclusion `{}`", target.label()),
                ));
            }
        }
        if self.allowed_actions.is_empty() {
            return Err(invalid(
                "allowed_actions",
                "at least one action kind is required",
            ));
        }
        let mut actions = BTreeSet::new();
        for action in &self.allowed_actions {
            if !actions.insert(*action) {
                return Err(invalid(
                    "allowed_actions",
                    format!("duplicate action `{}`", action.as_str()),
                ));
            }
        }

        if let Some(acceptance) = &self.acceptance {
            validate_text("accepted_by", &acceptance.accepted_by, 100)?;
            if !is_sha256(&acceptance.statement_hash) {
                return Err(invalid(
                    "acceptance",
                    "accepted statement hash must be 64 lowercase hexadecimal characters",
                ));
            }
            if acceptance.statement_hash != self.statement_hash() {
                return Err(invalid(
                    "acceptance",
                    "the accepted statement hash does not match the current engagement definition",
                ));
            }
        }
        Ok(())
    }

    /// Whether the operator accepted this exact definition.
    #[must_use]
    pub fn is_accepted(&self) -> bool {
        self.acceptance.is_some()
    }

    /// Whether a recorded acceptance matches the current definition.
    #[must_use]
    pub fn acceptance_valid(&self) -> bool {
        self.acceptance
            .as_ref()
            .is_some_and(|acceptance| acceptance.statement_hash == self.statement_hash())
    }

    /// Canonical, human-readable acceptance statement.
    #[must_use]
    pub fn statement(&self) -> String {
        let mut targets: Vec<_> = self.targets.iter().map(Target::label).collect();
        targets.sort();
        let mut exclusions: Vec<_> = self.exclusions.iter().map(Target::label).collect();
        exclusions.sort();
        let mut actions: Vec<_> = self.allowed_actions.clone();
        actions.sort();
        actions.dedup();
        let actions: Vec<_> = actions.iter().map(|action| action.as_str()).collect();
        let one_line = |value: &str| value.replace(['\r', '\n'], " ");
        format!(
            "ohmyhack engagement acceptance statement v1\n\
             id: {}\n\
             name: {}\n\
             authorization_ref: {}\n\
             operator: {}\n\
             not_before: {}\n\
             not_after: {}\n\
             allowed_actions: {}\n\
             targets:\n{}\n\
             exclusions:\n{}\n\
             data_handling: {}\n\
             stop_criteria: {}\n\
             emergency_contact: {}",
            self.id,
            one_line(&self.name),
            one_line(&self.authorization_ref),
            one_line(&self.operator),
            format_rfc3339(self.not_before),
            format_rfc3339(self.not_after),
            actions.join(", "),
            list_or_none(&targets),
            list_or_none(&exclusions),
            one_line(&self.data_handling),
            one_line(&self.stop_criteria),
            one_line(&self.emergency_contact),
        )
    }

    /// SHA-256 of [`Engagement::statement`].
    #[must_use]
    pub fn statement_hash(&self) -> String {
        let digest = Sha256::digest(self.statement().as_bytes());
        hex::encode(digest)
    }

    /// Records acceptance of the current definition.
    pub fn accept(
        &mut self,
        accepted_by: &str,
        accepted_at: OffsetDateTime,
    ) -> Result<String, EngagementError> {
        if self.acceptance.is_some() {
            return Err(EngagementError::AlreadyAccepted(self.id.clone()));
        }
        validate_text("accepted_by", accepted_by, 100)?;
        self.validate()?;
        let statement_hash = self.statement_hash();
        self.acceptance = Some(Acceptance {
            accepted_at,
            accepted_by: accepted_by.to_owned(),
            statement_hash: statement_hash.clone(),
        });
        self.validate()?;
        Ok(statement_hash)
    }

    /// Compact representation used by listings and JSON output.
    #[must_use]
    pub fn summary(&self) -> EngagementSummary {
        EngagementSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            authorization_ref: self.authorization_ref.clone(),
            operator: self.operator.clone(),
            not_before: format_rfc3339(self.not_before),
            not_after: format_rfc3339(self.not_after),
            accepted: self.is_accepted(),
            acceptance_valid: self.acceptance_valid(),
            allowed_actions: self.allowed_actions.clone(),
            targets: self.targets.len(),
            exclusions: self.exclusions.len(),
        }
    }
}

/// Listing entry that never includes free-form operator text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngagementSummary {
    /// Engagement slug.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Signed authorization reference.
    pub authorization_ref: String,
    /// Accountable operator.
    pub operator: String,
    /// Window start in RFC 3339.
    pub not_before: String,
    /// Window end in RFC 3339.
    pub not_after: String,
    /// Whether an acceptance record exists.
    pub accepted: bool,
    /// Whether that acceptance still matches the definition.
    pub acceptance_valid: bool,
    /// Allowed action kinds.
    pub allowed_actions: Vec<ActionKind>,
    /// Number of scope entries.
    pub targets: usize,
    /// Number of exclusions.
    pub exclusions: usize,
}

/// Formats a timestamp as RFC 3339 UTC.
#[must_use]
pub fn format_rfc3339(value: OffsetDateTime) -> String {
    value
        .to_offset(time::UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_else(|_| value.to_string())
}

/// Parses an RFC 3339 timestamp, normalizing it to UTC.
pub fn parse_rfc3339(value: &str) -> Result<OffsetDateTime, EngagementError> {
    OffsetDateTime::parse(value.trim(), &Rfc3339)
        .map(|time| time.to_offset(time::UtcOffset::UTC))
        .map_err(|error| EngagementError::Time(format!("`{value}` is not RFC 3339: {error}")))
}

pub(crate) fn validate_id(id: &str) -> Result<(), EngagementError> {
    if !(3..=64).contains(&id.len()) {
        return Err(invalid(
            "id",
            "engagement id must contain between 3 and 64 characters",
        ));
    }
    if !id
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(invalid(
            "id",
            "engagement id can only contain lowercase ASCII letters, digits, and hyphens",
        ));
    }
    if id.starts_with('-') || id.ends_with('-') {
        return Err(invalid(
            "id",
            "engagement id cannot start or end with a hyphen",
        ));
    }
    Ok(())
}

fn validate_text(field: &'static str, value: &str, max: usize) -> Result<(), EngagementError> {
    if value.trim().is_empty() {
        return Err(invalid(field, "value is required"));
    }
    if value.len() > max {
        return Err(invalid(field, format!("value exceeds {max} bytes")));
    }
    if value.chars().any(char::is_control) {
        return Err(invalid(
            field,
            "value cannot contain control characters or newlines",
        ));
    }
    Ok(())
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn list_or_none(values: &[String]) -> String {
    if values.is_empty() {
        "  (none)".to_owned()
    } else {
        values
            .iter()
            .map(|value| format!("  {value}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TargetKind;

    fn engagement() -> Engagement {
        Engagement {
            schema: SCHEMA_VERSION,
            id: "acme-q1".into(),
            name: "Acme Q1".into(),
            authorization_ref: "SOW-2026-014".into(),
            operator: "sudo3rs".into(),
            not_before: parse_rfc3339("2026-01-01T00:00:00Z").unwrap(),
            not_after: parse_rfc3339("2026-01-31T23:59:59Z").unwrap(),
            allowed_actions: vec![ActionKind::Observe, ActionKind::Validate],
            targets: vec![
                Target::parse(TargetKind::Domain, "staging.example.com").unwrap(),
                Target::parse(TargetKind::Cidr, "10.10.0.0/24").unwrap(),
            ],
            exclusions: vec![Target::parse(TargetKind::Domain, "prod.example.com").unwrap()],
            data_handling: "Keep evidence in the encrypted engagement volume.".into(),
            stop_criteria: "Stop on any sign of production impact.".into(),
            emergency_contact: "soc@example.com".into(),
            acceptance: None,
        }
    }

    #[test]
    fn engagement_validates_and_accepts_exact_statement() {
        let mut engagement = engagement();
        engagement.validate().unwrap();
        let hash = engagement
            .accept("sudo3rs", parse_rfc3339("2026-01-01T00:00:00Z").unwrap())
            .unwrap();
        assert_eq!(hash, engagement.statement_hash());
        assert!(engagement.acceptance_valid());
        engagement
            .targets
            .push(Target::parse(TargetKind::Domain, "api.example.com").unwrap());
        assert!(!engagement.acceptance_valid());
        assert!(engagement.validate().is_err());
    }

    #[test]
    fn engagement_rejects_bad_windows_and_duplicates() {
        let mut bad_window = engagement();
        bad_window.not_after = bad_window.not_before;
        assert!(bad_window.validate().is_err());

        let mut duplicate = engagement();
        let first = duplicate.targets[0].clone();
        duplicate.targets.push(first);
        assert!(duplicate.validate().is_err());
    }

    #[test]
    fn statement_order_is_canonical() {
        let mut first = engagement();
        let second = engagement();
        first.targets.reverse();
        first.allowed_actions.reverse();
        second.validate().unwrap();
        assert_eq!(first.statement(), second.statement());
        assert_eq!(first.statement_hash(), second.statement_hash());
    }
}
