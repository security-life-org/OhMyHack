//! Strongly typed identifiers.
//!
//! Identifiers are newtypes over `String` so that a session id cannot be
//! accidentally passed where a tool-call id is expected. Generated ids carry a
//! short, human-readable prefix (`ses-...`, `tc-...`) to make logs and audit
//! records easier to scan.

use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

macro_rules! define_id {
    ($name:ident, $prefix:literal, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// Generates a new random identifier with the type prefix.
            #[must_use]
            pub fn new() -> Self {
                Self(format!("{}-{}", $prefix, Uuid::new_v4()))
            }

            /// Returns the identifier as a string slice.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Consumes the identifier and returns the inner string.
            #[must_use]
            pub fn into_inner(self) -> String {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
    };
}

define_id!(SessionId, "ses", "Identifier for an agent session.");
define_id!(MessageId, "msg", "Identifier for a persisted message.");
define_id!(
    ToolCallId,
    "tc",
    "Identifier correlating a tool call with its result."
);
define_id!(
    ToolExecutionId,
    "tex",
    "Identifier for a persisted tool execution."
);
define_id!(
    ApprovalId,
    "apr",
    "Identifier for a persisted approval decision."
);
define_id!(AuditEventId, "evt", "Identifier for an audit event.");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ids_have_prefix_and_are_unique() {
        let a = SessionId::new();
        let b = SessionId::new();
        assert!(a.as_str().starts_with("ses-"));
        assert_ne!(a, b);
    }

    #[test]
    fn ids_roundtrip_through_serde() {
        let id = ToolCallId::new();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{id}\""));
        let back: ToolCallId = serde_json::from_str(&json).unwrap();
        assert_eq!(id, back);
    }
}
