//! Offline review and export of analyst-authored findings. No discovery or verification is performed.
//!
//! Input is a JSON object with `schema_version: 1` and a `findings` array.
//! Supply redacted evidence summaries; neither output format redacts secrets.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};

use crate::error::{CliError, CliResult};

const MAX_INPUT_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Args)]
pub struct FindingsArgs {
    #[command(subcommand)]
    pub command: FindingsCommand,
}

#[derive(Debug, Subcommand)]
pub enum FindingsCommand {
    /// Validate and review a local findings file, highest severity first.
    Review {
        #[arg(value_name = "PATH")]
        input: PathBuf,
    },
    /// Export a validated report to stdout without changing the input.
    Export {
        #[arg(value_name = "PATH")]
        input: PathBuf,
        #[arg(long, value_enum, default_value = "markdown")]
        format: Format,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Format {
    Markdown,
    Json,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Report {
    schema_version: u32,
    findings: Vec<Finding>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Finding {
    id: String,
    title: String,
    severity: Severity,
    asset: String,
    evidence: String,
    impact: String,
    remediation: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Severity {
    Critical,
    High,
    Medium,
    Low,
    Informational,
}

impl Severity {
    const ALL: [Self; 5] = [
        Self::Critical,
        Self::High,
        Self::Medium,
        Self::Low,
        Self::Informational,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Critical => "Critical",
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
            Self::Informational => "Informational",
        }
    }
}

/// Run without loading an app, calling a provider, or starting a tool.
/// `json` selects JSON for review or export, matching the global CLI flag.
pub fn run(args: FindingsArgs, json: bool, quiet: bool) -> CliResult<()> {
    let (input, format) = match args.command {
        FindingsCommand::Review { input } => (input, Format::Markdown),
        FindingsCommand::Export { input, format } => (input, format),
    };
    let format = if json { Format::Json } else { format };
    if !std::fs::metadata(&input)
        .map_err(|e| CliError::Message(format!("cannot inspect findings file {input:?}: {e}")))?
        .is_file()
    {
        return Err(CliError::Usage("expected a regular findings file".into()));
    }
    let file = File::open(&input)
        .map_err(|e| CliError::Message(format!("cannot open findings file {input:?}: {e}")))?;
    if !file.metadata()?.is_file() {
        return Err(CliError::Usage("expected a regular findings file".into()));
    }
    let report =
        parse(file).map_err(|e| CliError::Message(format!("findings file {input:?}: {e}")))?;
    if !quiet || matches!(format, Format::Json) {
        io::stdout()
            .lock()
            .write_all(render(&report, format)?.as_bytes())?;
    }
    Ok(())
}

fn parse(reader: impl Read) -> CliResult<Report> {
    let mut bytes = Vec::new();
    reader.take(MAX_INPUT_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err(CliError::Message("input exceeds the 4 MiB limit".into()));
    }
    let mut report: Report = serde_json::from_slice(&bytes)
        .map_err(|e| CliError::Message(format!("invalid report JSON: {e}")))?;
    if report.schema_version != 1 {
        return Err(CliError::Message("expected schema_version 1".into()));
    }

    let mut ids = BTreeSet::new();
    for (index, finding) in report.findings.iter().enumerate() {
        let id = &finding.id;
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(CliError::Message(format!(
                "findings[{index}].id must contain only ASCII letters, digits, '-' or '_'"
            )));
        }
        if !ids.insert(id) {
            return Err(CliError::Message(format!("duplicate finding ID: {id}")));
        }
        for (name, value) in [
            ("title", &finding.title),
            ("asset", &finding.asset),
            ("evidence", &finding.evidence),
            ("impact", &finding.impact),
            ("remediation", &finding.remediation),
        ] {
            if value.trim().is_empty() {
                return Err(CliError::Message(format!(
                    "findings[{index}].{name} must not be blank"
                )));
            }
        }
    }
    report
        .findings
        .sort_unstable_by(|a, b| a.severity.cmp(&b.severity).then_with(|| a.id.cmp(&b.id)));
    Ok(report)
}

fn render(report: &Report, format: Format) -> CliResult<String> {
    match format {
        Format::Markdown => Ok(markdown(report)),
        Format::Json => serde_json::to_string_pretty(report)
            .map(|json| json + "\n")
            .map_err(|e| CliError::Message(format!("cannot serialize findings: {e}"))),
    }
}

fn markdown(report: &Report) -> String {
    let mut out = String::from(
        "# Findings review\n\nAnalyst-supplied findings; not independently verified.\n\n",
    );
    let _ = writeln!(out, "**Total:** {}\n", report.findings.len());
    if report.findings.is_empty() {
        out.push_str("No findings supplied.\n");
        return out;
    }
    for severity in Severity::ALL {
        let count = report
            .findings
            .iter()
            .filter(|f| f.severity == severity)
            .count();
        let _ = writeln!(out, "- {}: {count}", severity.label());
    }
    for finding in &report.findings {
        let _ = writeln!(out, "\n## {} · {}\n", finding.severity.label(), finding.id);
        for (label, value) in [
            ("Title", &finding.title),
            ("Affected asset", &finding.asset),
            ("Evidence summary", &finding.evidence),
            ("Impact", &finding.impact),
            ("Remediation", &finding.remediation),
        ] {
            let _ = writeln!(out, "**{label}**\n");
            // Indent every line so authored strings cannot introduce Markdown markup.
            for line in value.lines() {
                out.push_str("    ");
                for ch in line.chars() {
                    if ch.is_control()
                        || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                    {
                        out.extend(ch.escape_default());
                    } else {
                        out.push(ch);
                    }
                }
                out.push('\n');
            }
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use serde_json::{Value, json};

    fn finding(id: &str, severity: &str) -> Value {
        json!({"id": id, "severity": severity, "title": "Audit retention below policy",
            "asset": "Archive", "evidence": "Configuration records 7 days.",
            "impact": "Shorter investigation window.", "remediation": "Set retention to 30 days."})
    }

    fn report(findings: Vec<Value>) -> Value {
        json!({"schema_version": 1, "findings": findings})
    }

    fn parse_value(value: &Value) -> CliResult<Report> {
        parse(value.to_string().as_bytes())
    }

    #[test]
    fn sorts_and_round_trips_json() {
        let low = finding("A", "low");
        let high_b = finding("B", "high");
        let high_a = finding("A2", "high");
        let parsed =
            parse_value(&report(vec![low.clone(), high_b.clone(), high_a.clone()])).unwrap();
        let output = render(&parsed, Format::Json).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&output).unwrap(),
            report(vec![high_a, high_b, low])
        );
    }

    #[test]
    fn rejects_invalid_reports() {
        let mut blank = finding("A", "high");
        blank["evidence"] = json!("  ");
        let mut unknown = finding("A", "high");
        unknown["unexpected"] = json!(true);
        for invalid in [
            json!({"schema_version": 2, "findings": []}),
            report(vec![blank]),
            report(vec![unknown]),
            report(vec![finding("A", "unknown")]),
            report(vec![finding("A", "high"), finding("A", "low")]),
            report(vec![finding("A B", "low")]),
        ] {
            assert!(parse_value(&invalid).is_err(), "accepted {invalid}");
        }
        assert!(parse(b"not JSON".as_slice()).is_err());
        assert!(
            parse(io::repeat(b' '))
                .unwrap_err()
                .to_string()
                .contains("4 MiB")
        );
    }

    #[test]
    fn markdown_treats_fields_as_literal_text() {
        let mut entry = finding("A", "high");
        entry["evidence"] = json!("# Not a heading\n<img>\u{1b}");
        let output = markdown(&parse_value(&report(vec![entry])).unwrap());
        assert!(output.contains("- High: 1\n"));
        assert!(output.contains("## High · A\n"));
        assert!(output.contains("\n    # Not a heading\n    <img>\\u{1b}\n"));
        assert!(markdown(&parse_value(&report(vec![])).unwrap()).contains("No findings supplied."));
    }

    #[test]
    fn clap_parses_both_subcommands() {
        #[derive(Parser)]
        struct TestCli {
            #[command(flatten)]
            findings: FindingsArgs,
        }
        let parsed = TestCli::try_parse_from(["findings", "review", "report.json"]).unwrap();
        assert!(matches!(
            parsed.findings.command,
            FindingsCommand::Review { .. }
        ));
        let parsed =
            TestCli::try_parse_from(["findings", "export", "report.json", "--format", "json"])
                .unwrap();
        assert!(matches!(
            parsed.findings.command,
            FindingsCommand::Export {
                format: Format::Json,
                ..
            }
        ));
        assert!(
            TestCli::try_parse_from(["findings", "export", "report.json", "--format", "xml"])
                .is_err()
        );
    }
}
