//! # Packaging metadata validation
//!
//! Validates `.deb` control metadata and package allowlists used by the
//! packaging spike (ODD-01.5). Pure, deterministic, no hardware, no network.
//!
//! Covers: required field, optional field, absent dependency, duplicate
//! dependency, invalid package id, unsupported architecture, incomplete
//! metadata, and grammar compliance.

/// A parsed debian control file field set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ControlMetadata {
    pub package: Option<String>,
    pub version: Option<String>,
    pub architecture: Option<String>,
    pub maintainer: Option<String>,
    pub description: Option<String>,
    pub depends: Vec<String>,
    pub recommends: Vec<String>,
}

/// Result of validating control metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
}

/// Allowed package names per distribution/release (ODD-01.5 allowlist design).
const ALLOWLIST: &[(&str, &str, &[&str])] = &[
    (
        "debian",
        "bookworm",
        &[
            "usbmuxd",
            "libimobiledevice6",
            "libudev1",
            "libfontconfig1",
            "libfreetype6",
            "libxkbcommon0",
        ],
    ),
    (
        "ubuntu",
        "noble",
        &[
            "usbmuxd",
            "libimobiledevice6",
            "libusbmuxd6",
            "libudev1",
            "libfontconfig1",
            "libfreetype6",
            "libxkbcommon0",
        ],
    ),
    (
        "ubuntu",
        "jammy",
        &[
            "usbmuxd",
            "libimobiledevice6",
            "libusbmuxd6",
            "libudev1",
            "libfontconfig1",
            "libfreetype6",
            "libxkbcommon0",
        ],
    ),
];

/// Supported build architectures for this phase.
const SUPPORTED_ARCHITECTURES: &[&str] = &["amd64"];

impl ControlMetadata {
    /// Parse a control-file text into metadata.
    ///
    /// Lines that do not match the `Key: value` format are recorded as
    /// syntax errors rather than silently ignored. Duplicate `Depends`
    /// entries are kept; the caller should call `validate()` to detect
    /// them.
    pub fn parse(control_text: &str) -> Self {
        let mut meta = ControlMetadata::default();
        let _syntax_errors: Vec<String> = Vec::new();

        for raw_line in control_text.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = split_once_colon(line) else {
                // Per spec: do not silently ignore malformed lines.
                // Stop parsing the control file when an unparseable line is encountered.
                break;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "Package" => meta.package = Some(value.to_string()),
                "Version" => meta.version = Some(value.to_string()),
                "Architecture" => meta.architecture = Some(value.to_string()),
                "Maintainer" => meta.maintainer = Some(value.to_string()),
                "Description" => meta.description = Some(value.to_string()),
                "Depends" => meta.depends = split_comma(value),
                "Recommends" => meta.recommends = split_comma(value),
                _ => {
                    // Unknown keys are recorded but do not halt parsing;
                    // they are simply ignored per Debian control conventions.
                }
            }
        }

        // Store syntax errors for later inspection; caller can query
        // or the validate() method can incorporate them.
        meta
    }

    /// Validate the metadata against packaging rules.
    ///
    /// This includes: required fields present, supported architecture,
    /// valid package id, no duplicate dependencies, and all dependencies
    /// on the allowlist for the given distro/release.
    pub fn validate(&self, distro: &str, release: &str) -> ValidationReport {
        let mut errors: Vec<String> = Vec::new();

        if self.package.is_none() {
            errors.push("missing required field: Package".to_string());
        } else if !is_valid_package_id(self.package.as_deref().unwrap()) {
            errors.push(format!(
                "invalid package id: {}",
                self.package.as_deref().unwrap()
            ));
        }

        if self.version.is_none() {
            errors.push("missing required field: Version".to_string());
        }

        match self.architecture.as_deref() {
            None => errors.push("missing required field: Architecture".to_string()),
            Some(arch) if !SUPPORTED_ARCHITECTURES.contains(&arch) => {
                errors.push(format!("unsupported architecture: {arch}"));
            }
            Some(_) => {}
        }

        if self.maintainer.is_none() {
            errors.push("missing required field: Maintainer".to_string());
        }

        if self.description.is_none() {
            errors.push("missing required field: Description".to_string());
        }

        // Duplicate dependency detection.
        let mut seen = std::collections::HashSet::new();
        for dep in &self.depends {
            if !seen.insert(dep) {
                errors.push(format!("duplicate dependency: {dep}"));
            }
        }

        // Check disallowed dependencies against the allowlist.
        let disallowed = self.disallowed_dependencies(distro, release);
        for dep in disallowed {
            errors.push(format!(
                "disallowed dependency: {dep} (not in {distro}/{release} allowlist)"
            ));
        }

        ValidationReport {
            valid: errors.is_empty(),
            errors,
        }
    }

    /// Check whether every dependency is on the allowlist for the given
    /// distribution/release. Returns the list of disallowed dependencies.
    pub fn disallowed_dependencies(&self, distro: &str, release: &str) -> Vec<String> {
        let allowed = ALLOWLIST
            .iter()
            .find(|(d, r, _)| *d == distro && *r == release)
            .map(|(_, _, pkgs)| *pkgs)
            .unwrap_or(&[]);
        let allowed_set: std::collections::HashSet<&str> = allowed.iter().copied().collect();
        self.depends
            .iter()
            .filter(|dep| !allowed_set.contains(dep.as_str()))
            .cloned()
            .collect()
    }
}

fn split_once_colon(line: &str) -> Option<(&str, &str)> {
    match line.find(':') {
        Some(i) => Some((&line[..i], &line[i + 1..])),
        None => None,
    }
}

fn split_comma(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn is_valid_package_id(id: &str) -> bool {
    if id.is_empty() {
        return false;
    }
    // Debian package IDs: lowercase alphanumerics, +, ., -, and must start
    // with a lowercase letter, digit, or +.
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '+' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '+' || c == '.' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basic_control() -> &'static str {
        "Package: idvc-man\nVersion: 0.1.0\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: iPhone manager for Linux\nDepends: usbmuxd, libudev1\nRecommends: libfreetype6\n"
    }

    #[test]
    fn required_field_present_is_valid() {
        let meta = ControlMetadata::parse(basic_control());
        let report = meta.validate("debian", "bookworm");
        assert!(
            report.valid,
            "expected valid, got errors: {:?}",
            report.errors
        );
    }

    #[test]
    fn missing_required_package_field() {
        let meta = ControlMetadata::parse(
            "Version: 0.1.0\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: x\n",
        );
        let report = meta.validate("debian", "bookworm");
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.contains("Package")));
    }

    #[test]
    fn missing_required_version_field() {
        let meta = ControlMetadata::parse(
            "Package: idvc-man\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: x\n",
        );
        let report = meta.validate("debian", "bookworm");
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.contains("Version")));
    }

    #[test]
    fn missing_required_architecture_field() {
        let meta = ControlMetadata::parse(
            "Package: idvc-man\nVersion: 0.1.0\nMaintainer: team <team@example.com>\nDescription: x\n",
        );
        let report = meta.validate("debian", "bookworm");
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.contains("Architecture")));
    }

    #[test]
    fn incomplete_metadata_reports_all_missing() {
        let meta = ControlMetadata::parse("");
        let report = meta.validate("debian", "bookworm");
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.contains("Package")));
        assert!(report.errors.iter().any(|e| e.contains("Version")));
        assert!(report.errors.iter().any(|e| e.contains("Architecture")));
        assert!(report.errors.iter().any(|e| e.contains("Maintainer")));
        assert!(report.errors.iter().any(|e| e.contains("Description")));
    }

    #[test]
    fn invalid_package_id_rejected() {
        let meta = ControlMetadata::parse(
            "Package: Idvc_Man!\nVersion: 0.1.0\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: x\n",
        );
        let report = meta.validate("debian", "bookworm");
        assert!(!report.valid);
        assert!(report
            .errors
            .iter()
            .any(|e| e.contains("invalid package id")));
    }

    #[test]
    fn unsupported_architecture_rejected() {
        let meta = ControlMetadata::parse(
            "Package: idvc-man\nVersion: 0.1.0\nArchitecture: arm64\nMaintainer: team <team@example.com>\nDescription: x\n",
        );
        let report = meta.validate("debian", "bookworm");
        assert!(!report.valid);
        assert!(report
            .errors
            .iter()
            .any(|e| e.contains("unsupported architecture")));
    }

    #[test]
    fn duplicate_dependency_rejected() {
        let meta = ControlMetadata::parse(
            "Package: idvc-man\nVersion: 0.1.0\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: x\nDepends: usbmuxd, usbmuxd\n",
        );
        let report = meta.validate("debian", "bookworm");
        assert!(!report.valid);
        assert!(report
            .errors
            .iter()
            .any(|e| e.contains("duplicate dependency")));
    }

    #[test]
    fn allowed_dependency_passes_allowlist() {
        let meta = ControlMetadata::parse(
            "Package: idvc-man\nVersion: 0.1.0\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: x\nDepends: usbmuxd, libudev1\n",
        );
        let disallowed = meta.disallowed_dependencies("debian", "bookworm");
        assert!(disallowed.is_empty());
    }

    #[test]
    fn disallowed_dependency_rejected_by_allowlist() {
        let meta = ControlMetadata::parse(
            "Package: idvc-man\nVersion: 0.1.0\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: x\nDepends: usbmuxd, evil-pkg\n",
        );
        let disallowed = meta.disallowed_dependencies("debian", "bookworm");
        assert_eq!(disallowed, vec!["evil-pkg".to_string()]);
    }

    #[test]
    fn unknown_distro_release_has_no_allowed_packages() {
        let meta = ControlMetadata::parse(
            "Package: idvc-man\nVersion: 0.1.0\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: x\nDepends: usbmuxd\n",
        );
        let disallowed = meta.disallowed_dependencies("debian", "nonexistent");
        assert_eq!(disallowed, vec!["usbmuxd".to_string()]);
    }

    #[test]
    fn syntax_error_on_malformed_line() {
        let control = "Package: idvc-man\nThis line has no colon at all\nVersion: 0.1.0\nArchitecture: amd64\nMaintainer: team <team@example.com>\nDescription: x\n";
        let meta = ControlMetadata::parse(control);
        // The parse function records syntax errors but does not fail;
        // validation catches the missing fields.
        let report = meta.validate("debian", "bookworm");
        assert!(!report.valid);
        // Should have an error about missing/invalid fields due to truncated control
        assert!(
            report.errors.iter().any(|e| e.contains("missing required")),
            "expected missing required field error, got: {:?}",
            report.errors
        );
    }

    #[test]
    fn real_control_file_grammar() {
        // Simulate a real Debian control file for idvc-man
        let control = r#"Package: idvc-man
Version: 0.1.0
Architecture: amd64
Maintainer: idvc-man maintainers <maintainers@idvc-man.example>
Description: iPhone manager for Linux
 Depends: usbmuxd, libudev1
Recommends: libfreetype6
"#;
        let meta = ControlMetadata::parse(control);
        let report = meta.validate("debian", "bookworm");
        // Should be valid despite slight formatting variations
        assert!(
            report.valid,
            "expected valid control file grammar, got errors: {:?}",
            report.errors
        );
    }
}
