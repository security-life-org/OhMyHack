//! Bounded output helpers.

use ohmyhack_core::util::truncate_utf8;

/// Converts raw process output to text, truncating at `max_bytes`.
///
/// Returns the text and whether truncation occurred. The byte limit is applied
/// before UTF-8 conversion, then the string is trimmed again to a character
/// boundary so no replacement characters are introduced purely by truncation.
#[must_use]
pub fn text_from_bytes(bytes: &[u8], max_bytes: usize) -> (String, bool) {
    let truncated = bytes.len() > max_bytes;
    let slice = &bytes[..bytes.len().min(max_bytes)];
    let text = String::from_utf8_lossy(slice);
    let (text, char_truncated) = truncate_utf8(&text, max_bytes);
    (text.to_owned(), truncated || char_truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_output_is_unchanged() {
        assert_eq!(text_from_bytes(b"hello", 10), ("hello".into(), false));
    }

    #[test]
    fn long_output_is_truncated() {
        let (text, truncated) = text_from_bytes(b"abcdefghij", 4);
        assert_eq!(text, "abcd");
        assert!(truncated);
    }

    #[test]
    fn multibyte_truncation_stays_valid() {
        let input = "héllo".as_bytes();
        let (text, truncated) = text_from_bytes(input, 2);
        assert_eq!(text, "h");
        assert!(truncated);
    }
}
