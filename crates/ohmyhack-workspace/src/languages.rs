//! File classification and language detection.

use std::path::Path;

/// Coarse classification used for repository summaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Source,
    Test,
    Documentation,
    Configuration,
    Manifest,
    Lockfile,
    Other,
}

impl FileKind {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Test => "test",
            Self::Documentation => "documentation",
            Self::Configuration => "configuration",
            Self::Manifest => "manifest",
            Self::Lockfile => "lockfile",
            Self::Other => "other",
        }
    }
}

/// Lockfiles are dependency state, not project definitions.
const LOCKFILES: &[&str] = &[
    "Cargo.lock",
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "poetry.lock",
    "Pipfile.lock",
    "go.sum",
    "composer.lock",
    "Gemfile.lock",
    "mix.lock",
];

/// Detects a source language from a file extension.
#[must_use]
pub fn detect_language(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "rs" => "rust",
        "py" | "pyi" => "python",
        "go" => "go",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" | "jsx" => "tsx",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "rb" => "ruby",
        "php" => "php",
        "cs" => "csharp",
        "swift" => "swift",
        "sh" | "bash" | "zsh" => "shell",
        "ps1" | "psm1" => "powershell",
        "lua" => "lua",
        "zig" => "zig",
        "ex" | "exs" => "elixir",
        "erl" | "hrl" => "erlang",
        "scala" => "scala",
        "sql" => "sql",
        "sol" => "solidity",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "json" => "json",
        "md" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" => "css",
        _ => return None,
    })
}

/// Returns whether the path looks like a test.
#[must_use]
pub fn is_test_path(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let in_test_dir = path.components().any(|component| {
        matches!(
            component.as_os_str().to_str(),
            Some("test" | "tests" | "spec" | "specs" | "__tests__")
        )
    });
    in_test_dir
        || name.starts_with("test_")
        || name.ends_with("_test.rs")
        || name.ends_with("_test.go")
        || name.ends_with("_test.py")
        || name.ends_with(".test.ts")
        || name.ends_with(".test.tsx")
        || name.ends_with(".spec.ts")
        || name.ends_with(".spec.js")
}

/// Classifies a path into a coarse bucket.
#[must_use]
pub fn classify(path: &Path) -> FileKind {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if crate::manifests::detect(path).is_some() {
        return FileKind::Manifest;
    }
    if LOCKFILES.contains(&name) {
        return FileKind::Lockfile;
    }
    if is_test_path(path) {
        return FileKind::Test;
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "md" | "markdown" | "rst" | "adoc" => FileKind::Documentation,
        "toml" | "yaml" | "yml" | "json" | "ini" | "conf" | "cfg" => FileKind::Configuration,
        "rs" | "py" | "go" | "js" | "mjs" | "ts" | "tsx" | "jsx" | "c" | "h" | "cc" | "cpp"
        | "hpp" | "java" | "kt" | "rb" | "php" | "cs" | "swift" | "sh" | "bash" | "zsh" | "ps1"
        | "lua" | "zig" | "ex" | "exs" | "erl" | "scala" | "sql" | "sol" => FileKind::Source,
        _ => FileKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_languages() {
        assert_eq!(detect_language(Path::new("src/lib.rs")), Some("rust"));
        assert_eq!(detect_language(Path::new("app.py")), Some("python"));
        assert_eq!(detect_language(Path::new("web/app.tsx")), Some("tsx"));
        assert_eq!(detect_language(Path::new("README")), None);
    }

    #[test]
    fn classifies_tests_and_docs() {
        assert_eq!(classify(Path::new("tests/security.rs")), FileKind::Test);
        assert_eq!(classify(Path::new("src/parser_test.rs")), FileKind::Test);
        assert_eq!(classify(Path::new("README.md")), FileKind::Documentation);
        assert_eq!(classify(Path::new("Cargo.toml")), FileKind::Manifest);
        assert_eq!(classify(Path::new("Cargo.lock")), FileKind::Lockfile);
        assert_eq!(classify(Path::new("src/lib.rs")), FileKind::Source);
    }
}
