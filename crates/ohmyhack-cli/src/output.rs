//! Output formatting shared by every command.
//!
//! Machine-readable output goes to stdout as one JSON document when `--json` is
//! set. Human output is plain text. Diagnostics always go to stderr.

use serde_json::Value;
use std::io::{self, Write};

/// How command output should be rendered.
#[derive(Debug, Clone, Copy)]
pub struct Output {
    pub json: bool,
    pub quiet: bool,
    pub verbose: bool,
}

impl Output {
    /// Creates an output configuration.
    #[must_use]
    pub const fn new(json: bool, quiet: bool, verbose: bool) -> Self {
        Self {
            json,
            quiet,
            verbose,
        }
    }

    /// Prints one human-readable line unless quiet.
    pub fn line(&self, text: impl AsRef<str>) {
        if !self.quiet && !self.json {
            println!("{}", text.as_ref());
        }
    }

    /// Prints a section title unless quiet or JSON output is requested.
    pub fn title(&self, text: impl AsRef<str>) {
        if !self.quiet && !self.json {
            println!();
            println!("{}", text.as_ref());
        }
    }

    /// Prints a diagnostic line to stderr.
    pub fn warn(&self, text: impl AsRef<str>) {
        if !self.quiet {
            eprintln!("warning: {}", text.as_ref());
        }
    }

    /// Prints an informational line to stderr when verbose.
    pub fn detail(&self, text: impl AsRef<str>) {
        if self.verbose && !self.json {
            eprintln!("{}", text.as_ref());
        }
    }

    /// Emits a JSON document to stdout.
    pub fn emit_json(&self, value: &Value) {
        let rendered = serde_json::to_string_pretty(value)
            .unwrap_or_else(|error| format!("{{\"error\":\"{error}\"}}"));
        println!("{rendered}");
    }

    /// Emits a JSON document when `--json` is set; otherwise uses `human`.
    pub fn structured(&self, value: &Value, human: impl FnOnce()) {
        if self.json {
            self.emit_json(value);
        } else {
            human();
        }
    }
}

/// Writes a line to stdout, ignoring broken-pipe errors from `| head`.
pub fn write_stdout(text: &str) {
    let mut stdout = io::stdout().lock();
    let _ = writeln!(stdout, "{text}");
}
