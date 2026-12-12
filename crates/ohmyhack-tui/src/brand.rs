//! Product brand assets shared by the terminal UI and CLI.

/// Slant banner for the empty chat state and the `init` welcome.
pub const LOGO: &str = r"       __              __            __
 ___  / /  __ _  __ __/ /  ___ _____/ /__
/ _ \/ _ \/  ' \/ // / _ \/ _ `/ __/  '_/
\___/_//_/_/_/_/\_, /_//_/\_,_/\__/_/\_\
               /___/";

/// Attribution shown under the banner.
pub const TAGLINE: &str = "by sudo3rs";

/// One-line attribution for footers.
pub const FOOTER: &str = "ohmyhack by sudo3rs";

/// Number of columns in [`LOGO`].
#[must_use]
pub fn logo_width() -> usize {
    LOGO.lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0)
}

/// Renders the banner with an attribution line.
#[must_use]
pub fn banner() -> String {
    format!("{LOGO}\n{TAGLINE}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_is_compact_and_signed() {
        assert!(logo_width() <= 60);
        assert!(LOGO.lines().count() <= 8);
        assert!(banner().contains("sudo3rs"));
    }
}
