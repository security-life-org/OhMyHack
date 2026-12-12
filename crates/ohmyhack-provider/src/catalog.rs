//! Static adapter capability catalog used by the CLI and `doctor`.

use ohmyhack_core::config::ProviderKind;

/// Capability summary for a provider family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterInfo {
    pub kind: ProviderKind,
    /// Whether a working transport is compiled in.
    pub implemented: bool,
    pub notes: &'static str,
}

/// Returns capability information for a provider family.
#[must_use]
pub fn adapter_info(kind: ProviderKind) -> AdapterInfo {
    match kind {
        ProviderKind::Anthropic => AdapterInfo {
            kind,
            implemented: true,
            notes: "non-streaming text completion; no remote model discovery",
        },
        ProviderKind::OpenAi => AdapterInfo {
            kind,
            implemented: true,
            notes: "non-streaming text completion; no remote model discovery",
        },
        ProviderKind::Google => AdapterInfo {
            kind,
            implemented: true,
            notes: "non-streaming text completion; no remote model discovery",
        },
        ProviderKind::Ollama => AdapterInfo {
            kind,
            implemented: true,
            notes: "non-streaming text completion; no remote model discovery",
        },
        ProviderKind::OpenAiCompatible => AdapterInfo {
            kind,
            implemented: true,
            notes: "non-streaming text completion; no remote model discovery",
        },
        ProviderKind::Vllm => AdapterInfo {
            kind,
            implemented: true,
            notes: "non-streaming text completion; no remote model discovery",
        },
    }
}

/// Returns every known provider family.
#[must_use]
pub fn catalog() -> Vec<AdapterInfo> {
    [
        ProviderKind::Anthropic,
        ProviderKind::OpenAi,
        ProviderKind::Google,
        ProviderKind::Ollama,
        ProviderKind::OpenAiCompatible,
        ProviderKind::Vllm,
    ]
    .into_iter()
    .map(adapter_info)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_covers_every_family_once() {
        let entries = catalog();
        assert_eq!(entries.len(), 6);
        let mut kinds: Vec<_> = entries.iter().map(|info| info.kind).collect();
        kinds.dedup();
        assert_eq!(kinds.len(), 6);
    }
}
