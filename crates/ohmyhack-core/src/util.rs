//! Small pure helpers shared across crates.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current wall-clock time in Unix milliseconds.
///
/// Session rows use `INTEGER` timestamps; a pre-1970 clock is treated as zero
/// rather than panicking.
#[must_use]
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Truncates a string to at most `max_bytes` on a UTF-8 character boundary.
///
/// Returns the truncated slice and whether truncation occurred.
#[must_use]
pub fn truncate_utf8(input: &str, max_bytes: usize) -> (&str, bool) {
    if input.len() <= max_bytes {
        return (input, false);
    }
    let mut boundary = max_bytes;
    while boundary > 0 && !input.is_char_boundary(boundary) {
        boundary -= 1;
    }
    (&input[..boundary], true)
}

/// Rough token estimate used when a provider-specific tokenizer is unavailable.
///
/// This is a budgeting heuristic, not an accounting primitive. Provider usage
/// counters remain authoritative once a response arrives.
#[must_use]
pub fn estimate_tokens(text: &str) -> usize {
    // ~4 bytes per token for English/code, never less than one token per call.
    text.len().div_ceil(4).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_respects_char_boundaries() {
        let text = "héllo";
        let (out, truncated) = truncate_utf8(text, 2);
        assert!(truncated);
        assert_eq!(out, "h");
        assert_eq!(text.len(), 6);
    }

    #[test]
    fn short_strings_are_untouched() {
        assert_eq!(truncate_utf8("abc", 10), ("abc", false));
    }

    #[test]
    fn token_estimate_is_positive() {
        assert!(estimate_tokens("") >= 1);
        assert_eq!(estimate_tokens("abcdefgh"), 2);
    }
}
