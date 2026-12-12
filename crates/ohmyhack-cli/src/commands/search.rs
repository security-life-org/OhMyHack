use crate::{App, CliError, error::CliResult};
use ohmyhack_policy::{ActionCategory, PolicyAction, PolicyDecision};
use ohmyhack_workspace::{ScanOptions, WorkspaceRoot, scan};
use serde_json::json;

pub(super) fn execute(app: &App, keyword: &str) -> CliResult<()> {
    let keyword = keyword.trim().to_lowercase();
    if keyword.is_empty() {
        return Err(CliError::Usage(
            "search requires a non-empty keyword".into(),
        ));
    }
    let root = WorkspaceRoot::open(&app.workspace)?;
    let policy = app.policy()?;
    let snapshot = scan(&root, &ScanOptions::default())?;
    let mut paths: Vec<_> = snapshot
        .files
        .iter()
        .filter_map(|file| {
            let path = &file.path;
            if !path.to_lowercase().contains(&keyword) {
                return None;
            }
            let action = PolicyAction::path("search_files", ActionCategory::SearchFiles, path);
            matches!(policy.evaluate(&action), PolicyDecision::Allow).then_some(path)
        })
        .collect();
    paths.sort_unstable();
    let truncated = snapshot.truncated || paths.len() > 50;
    paths.truncate(50);
    app.output
        .structured(&json!({"paths": paths, "truncated": truncated}), || {
            if paths.is_empty() {
                app.output.line("No matching paths.");
            }
            for path in &paths {
                let safe: String = path.chars().flat_map(char::escape_debug).collect();
                app.output.line(safe);
            }
            if truncated {
                app.output
                    .warn("Search results may be incomplete (scan or result limit reached).");
            }
        });
    Ok(())
}
