//! Definitions for tools that are scaffolded but not implemented.
//!
//! The schemas are real: they document the intended contract and let the
//! registry reject malformed calls before returning `NotImplemented`. Every
//! built-in now has a real implementation, so this catalog is empty; it stays
//! as the extension point for future tools.

use ohmyhack_core::ToolDefinition;

/// Returns the scaffolded tool definitions.
#[must_use]
pub(super) fn stub_definitions() -> Vec<ToolDefinition> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_empty_now_that_everything_is_implemented() {
        assert!(stub_definitions().is_empty());
    }
}
