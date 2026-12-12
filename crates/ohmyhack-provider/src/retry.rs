//! Retry policy with backoff and jitter, shared by every provider call.
//!
//! Only retryable errors (`RateLimited`, `Timeout`, `Network`) are retried.
//! Authentication, invalid responses, and unknown models fail immediately so a
//! caller never retries a request that cannot succeed.

use crate::ProviderError;
use std::time::Duration;

/// Bounded retry configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Total attempts, including the first try.
    pub max_attempts: u32,
    /// Base delay before the first retry; doubles per attempt with jitter.
    pub base_delay: Duration,
    /// Hard cap for any single delay.
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay: Duration::from_millis(200),
            max_delay: Duration::from_secs(5),
        }
    }
}

impl RetryPolicy {
    /// Builds a policy with explicit bounds.
    #[must_use]
    pub fn new(max_attempts: u32, base_delay: Duration, max_delay: Duration) -> Self {
        Self {
            max_attempts: max_attempts.max(1),
            base_delay,
            max_delay: max_delay.max(base_delay),
        }
    }

    /// Disables retries; every call gets exactly one attempt.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            max_attempts: 1,
            base_delay: Duration::from_millis(0),
            max_delay: Duration::from_millis(0),
        }
    }

    /// Delay before `attempt` (1-based: the delay after the first failure).
    #[must_use]
    pub fn delay_for(&self, attempt: u32, retry_after_ms: Option<u64>) -> Duration {
        if let Some(millis) = retry_after_ms {
            let server = Duration::from_millis(millis);
            if !server.is_zero() {
                return server.min(self.max_delay);
            }
        }
        let shift = attempt.saturating_sub(1).min(6);
        let backoff = self.base_delay.saturating_mul(1 << shift);
        let jittered = backoff
            .as_millis()
            .saturating_mul(80 + u128::from(attempt % 5) * 10)
            / 100;
        Duration::from_millis(u64::try_from(jittered).unwrap_or(u64::MAX))
            .min(self.max_delay)
            .max(Duration::from_millis(1))
    }

    /// Whether the error is retryable; `None` means attempts are exhausted.
    #[must_use]
    pub fn should_retry(&self, attempt: u32, error: &ProviderError) -> bool {
        attempt < self.max_attempts && error.is_retryable()
    }

    /// Extracts a server-provided retry hint for rate limits.
    #[must_use]
    pub fn retry_hint(error: &ProviderError) -> Option<u64> {
        match error {
            ProviderError::RateLimited { retry_after_ms, .. } => *retry_after_ms,
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_retryable_errors_stop_immediately() {
        let policy = RetryPolicy::default();
        assert!(!policy.should_retry(
            1,
            &ProviderError::Authentication {
                provider: "x".into(),
                message: "bad key".into()
            }
        ));
        assert!(policy.should_retry(
            1,
            &ProviderError::Timeout {
                provider: "x".into()
            }
        ));
        assert!(!policy.should_retry(
            99,
            &ProviderError::Timeout {
                provider: "x".into()
            }
        ));
    }

    #[test]
    fn server_retry_after_is_honored_and_capped() {
        let policy = RetryPolicy::default();
        assert_eq!(
            policy.delay_for(1, Some(30_000)),
            Duration::from_secs(5),
            "capped at max_delay"
        );
        assert_eq!(policy.delay_for(1, Some(300)), Duration::from_millis(300));
    }

    #[test]
    fn backoff_grows_and_never_returns_zero() {
        let policy = RetryPolicy::default();
        let first = policy.delay_for(1, None);
        let third = policy.delay_for(3, None);
        assert!(third >= first);
        assert!(!first.is_zero());
    }
}
