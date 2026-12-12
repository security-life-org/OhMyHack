//! Circuit breaker for provider calls.
//!
//! After a configurable number of consecutive retryable failures the breaker
//! opens and calls fail fast for a cooldown window. One probe is allowed after
//! the window; success closes the breaker. Failures that are not retryable
//! (authentication, invalid response) never trip it, so a bad key does not
//! lock out a working endpoint.

use crate::ProviderError;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Closed,
    Open { until: Instant },
    HalfOpen,
}

/// Per-provider circuit breaker.
#[derive(Debug)]
pub struct CircuitBreaker {
    failures_to_open: u32,
    cooldown: Duration,
    state: Mutex<(State, u32)>,
}

impl CircuitBreaker {
    /// Builds a breaker that opens after `failures_to_open` consecutive failures.
    #[must_use]
    pub fn new(failures_to_open: u32, cooldown: Duration) -> Self {
        Self {
            failures_to_open: failures_to_open.max(1),
            cooldown,
            state: Mutex::new((State::Closed, 0)),
        }
    }

    /// Default breaker: 5 failures, 30 second cooldown.
    #[must_use]
    pub fn default_policy() -> Self {
        Self::new(5, Duration::from_secs(30))
    }

    /// Returns `Err` when the breaker is open.
    pub fn check(&self) -> Result<(), ProviderError> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match guard.0 {
            State::Closed => Ok(()),
            State::HalfOpen => Ok(()),
            State::Open { until } if Instant::now() >= until => {
                guard.0 = State::HalfOpen;
                Ok(())
            }
            State::Open { until } => {
                let remaining = until.saturating_duration_since(Instant::now());
                Err(ProviderError::CircuitOpen {
                    provider: String::new(),
                    remaining_ms: u64::try_from(remaining.as_millis()).unwrap_or(u64::MAX),
                })
            }
        }
    }

    /// Records a successful call.
    pub fn record_success(&self) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.0 = State::Closed;
        guard.1 = 0;
    }

    /// Records a failed call; only retryable failures count toward opening.
    pub fn record_failure(&self, error: &ProviderError) {
        if !error.is_retryable() {
            return;
        }
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.1 = guard.1.saturating_add(1);
        if matches!(guard.0, State::HalfOpen) || guard.1 >= self.failures_to_open {
            guard.0 = State::Open {
                until: Instant::now() + self.cooldown,
            };
            guard.1 = 0;
        }
    }

    /// Current state label for diagnostics.
    #[must_use]
    pub fn state_label(&self) -> &'static str {
        let guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match guard.0 {
            State::Closed => "closed",
            State::Open { .. } => "open",
            State::HalfOpen => "half_open",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeout() -> ProviderError {
        ProviderError::Timeout {
            provider: "x".into(),
        }
    }

    #[test]
    fn opens_after_threshold_and_fails_fast() {
        let breaker = CircuitBreaker::new(2, Duration::from_secs(30));
        breaker.check().unwrap();
        breaker.record_failure(&timeout());
        breaker.check().unwrap();
        breaker.record_failure(&timeout());
        assert_eq!(breaker.state_label(), "open");
        assert!(matches!(
            breaker.check(),
            Err(ProviderError::CircuitOpen { .. })
        ));
    }

    #[test]
    fn successful_probe_closes_the_breaker() {
        let breaker = CircuitBreaker::new(1, Duration::from_millis(10));
        breaker.record_failure(&timeout());
        assert!(breaker.check().is_err());
        std::thread::sleep(Duration::from_millis(15));
        breaker.check().unwrap();
        assert_eq!(breaker.state_label(), "half_open");
        breaker.record_success();
        assert_eq!(breaker.state_label(), "closed");
    }

    #[test]
    fn auth_failures_do_not_trip_the_breaker() {
        let breaker = CircuitBreaker::new(1, Duration::from_secs(30));
        breaker.record_failure(&ProviderError::Authentication {
            provider: "x".into(),
            message: "bad key".into(),
        });
        assert_eq!(breaker.state_label(), "closed");
    }
}
