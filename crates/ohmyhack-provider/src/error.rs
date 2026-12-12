//! Normalized provider errors.
//!
//! Errors keep the provider name and enough diagnostic detail to debug an
//! integration without leaking credentials. Adapters must never embed API keys
//! in error messages.

use thiserror::Error;

/// Errors surfaced by provider adapters.
#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("provider `{provider}` is not implemented yet: {detail}")]
    NotImplemented { provider: String, detail: String },

    #[error("authentication failed for provider `{provider}`: {message}")]
    Authentication { provider: String, message: String },

    #[error("provider `{provider}` rate limited the request (retry after {retry_after_ms:?} ms)")]
    RateLimited {
        provider: String,
        retry_after_ms: Option<u64>,
    },

    #[error("network error while calling `{provider}`: {message}")]
    Network { provider: String, message: String },

    #[error("provider `{provider}` returned an invalid response: {message}")]
    InvalidResponse { provider: String, message: String },

    #[error("model `{model}` is not available from provider `{provider}`")]
    ModelNotFound { provider: String, model: String },

    #[error("request to provider `{provider}` timed out")]
    Timeout { provider: String },

    #[error("request cancelled")]
    Cancelled,

    #[error("provider `{provider}` circuit is open; retry in {remaining_ms} ms")]
    CircuitOpen { provider: String, remaining_ms: u64 },

    #[error("provider error: {0}")]
    Other(String),
}

impl ProviderError {
    /// Convenience constructor for scaffolded adapters.
    #[must_use]
    pub fn not_implemented(provider: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::NotImplemented {
            provider: provider.into(),
            detail: detail.into(),
        }
    }

    /// Returns whether retrying the same request could plausibly succeed.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Timeout { .. } | Self::Network { .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retryability_is_explicit() {
        assert!(
            ProviderError::Timeout {
                provider: "mock".into()
            }
            .is_retryable()
        );
        assert!(
            !ProviderError::Authentication {
                provider: "mock".into(),
                message: "bad key".into()
            }
            .is_retryable()
        );
    }
}
