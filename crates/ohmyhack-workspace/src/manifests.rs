//! Dependency manifest detection.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Recognized manifest families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManifestKind {
    Cargo,
    Npm,
    Python,
    Go,
    Maven,
    Gradle,
    Composer,
    RubyGems,
    Elixir,
    CMake,
    Other,
}

impl ManifestKind {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Npm => "npm",
            Self::Python => "python",
            Self::Go => "go",
            Self::Maven => "maven",
            Self::Gradle => "gradle",
            Self::Composer => "composer",
            Self::RubyGems => "rubygems",
            Self::Elixir => "elixir",
            Self::CMake => "cmake",
            Self::Other => "other",
        }
    }
}

/// A detected manifest file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestInfo {
    pub path: String,
    pub kind: ManifestKind,
}

/// Detects a manifest from its filename.
#[must_use]
pub fn detect(path: &Path) -> Option<ManifestInfo> {
    let name = path.file_name()?.to_str()?;
    let kind = match name {
        "Cargo.toml" => ManifestKind::Cargo,
        "package.json" => ManifestKind::Npm,
        "pyproject.toml" | "setup.py" | "setup.cfg" | "requirements.txt" | "Pipfile" => {
            ManifestKind::Python
        }
        "go.mod" => ManifestKind::Go,
        "pom.xml" => ManifestKind::Maven,
        "build.gradle" | "build.gradle.kts" | "settings.gradle" | "settings.gradle.kts" => {
            ManifestKind::Gradle
        }
        "composer.json" => ManifestKind::Composer,
        "Gemfile" => ManifestKind::RubyGems,
        "mix.exs" => ManifestKind::Elixir,
        "CMakeLists.txt" => ManifestKind::CMake,
        _ => return None,
    };
    Some(ManifestInfo {
        path: path.to_string_lossy().replace('\\', "/"),
        kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_known_manifests() {
        assert_eq!(
            detect(Path::new("Cargo.toml")).unwrap().kind,
            ManifestKind::Cargo
        );
        assert_eq!(
            detect(Path::new("web/package.json")).unwrap().kind,
            ManifestKind::Npm
        );
        assert!(detect(Path::new("README.md")).is_none());
    }
}
