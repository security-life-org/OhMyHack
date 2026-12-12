//! Timeout resolution helpers.

use std::time::Duration;

/// Resolves an effective timeout.
///
/// A zero/absent request uses the default. Requests are capped by the maximum so
/// a tool cannot grant itself unbounded execution time.
#[must_use]
pub fn bounded_timeout(
    requested: Option<Duration>,
    default: Duration,
    maximum: Duration,
) -> Duration {
    match requested {
        Some(duration) if !duration.is_zero() => duration.min(maximum),
        _ => default.min(maximum),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_default_for_zero_and_none() {
        let default = Duration::from_secs(10);
        let max = Duration::from_secs(60);
        assert_eq!(bounded_timeout(None, default, max), default);
        assert_eq!(bounded_timeout(Some(Duration::ZERO), default, max), default);
    }

    #[test]
    fn caps_large_requests() {
        assert_eq!(
            bounded_timeout(
                Some(Duration::from_secs(600)),
                Duration::from_secs(10),
                Duration::from_secs(30)
            ),
            Duration::from_secs(30)
        );
    }
}
