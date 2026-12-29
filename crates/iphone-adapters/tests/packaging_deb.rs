//! Regression tests for Debian packaging (PR #13).
//!
//! These tests verify the structure of the Debian packaging files and the CI
//! flow statically, since `dpkg` tools are not available on the Arch host.
//! They guard against regressions: invalid Maintainer, missing changelog,
//! missing dpkg-gencontrol/dpkg-shlibdeps steps, and error-hiding conditionals.

use std::path::Path;

const REPO_ROOT: &str = env!("CARGO_MANIFEST_DIR");
const DEBIAN_CONTROL: &str = "../../packaging/deb/debian/control";
const DEBIAN_CHANGELOG: &str = "../../packaging/deb/debian/changelog";
const CI_WORKFLOW: &str = "../../.github/workflows/ci.yml";

fn read_repo_file(relative: &str) -> String {
    let path = Path::new(REPO_ROOT).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {relative}: {e}"))
}

fn control_field(control: &str, field: &str) -> Option<String> {
    for line in control.lines() {
        if let Some(rest) = line.strip_prefix(&format!("{field}:")) {
            return Some(rest.trim().to_string());
        }
    }
    None
}

#[test]
fn deb_control_has_required_fields() {
    let control = read_repo_file(DEBIAN_CONTROL);

    // Package field
    assert_eq!(
        control_field(&control, "Package"),
        Some("idvc-man".to_string()),
        "control must declare Package: idvc-man"
    );

    // Version field must be present and non-empty
    let version = control_field(&control, "Version");
    assert!(
        version.is_some() && !version.as_ref().unwrap().is_empty(),
        "control must declare a non-empty Version"
    );

    // Architecture must be amd64
    assert_eq!(
        control_field(&control, "Architecture"),
        Some("amd64".to_string()),
        "control must declare Architecture: amd64"
    );

    // Maintainer must be present (may be empty - no contact defined yet)
    assert!(
        control_field(&control, "Maintainer").is_some(),
        "control must declare a Maintainer field"
    );

    // Depends must include ${shlibs:Depends} for dpkg-shlibdeps substitution
    let depends = control_field(&control, "Depends").expect("control must declare Depends");
    assert!(
        depends.contains("${shlibs:Depends}"),
        "Depends must include ${{shlibs:Depends}} for shlibdeps substitution, got: {depends}"
    );

    // No inline comments after field values (dpkg-gencontrol does not accept them)
    for line in control.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('.') {
            continue;
        }
        if let Some(_idx) = trimmed.find(" #") {
            panic!("control has an inline comment on line: {trimmed}");
        }
    }
}

#[test]
fn deb_control_maintainer_is_not_a_url() {
    let control = read_repo_file(DEBIAN_CONTROL);
    let maintainer = control_field(&control, "Maintainer").unwrap_or_default();
    assert!(
        !maintainer.contains("http://") && !maintainer.contains("https://"),
        "Maintainer must be an email address, not a URL: {maintainer}"
    );
}

#[test]
fn deb_changelog_has_valid_rfc2822_date() {
    let changelog = read_repo_file(DEBIAN_CHANGELOG);

    // The changelog must have a date line in RFC 2822 format.
    // Format: " -- maintainer <email>  Day, DD Mon YYYY HH:MM:SS ZZZZ"
    let mut has_date_line = false;
    for line in changelog.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("-- ") && trimmed.contains(" <") && trimmed.contains(">") {
            // Must contain a day-of-week, month name, 4-digit year, time, and timezone offset.
            let has_dow = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                .iter()
                .any(|d| trimmed.contains(d));
            let has_month = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ]
            .iter()
            .any(|m| trimmed.contains(m));
            let has_year = trimmed
                .split_whitespace()
                .any(|t| t.len() == 4 && t.parse::<i32>().is_ok());
            let has_time = trimmed
                .split_whitespace()
                .any(|t| t.contains(':') && t.split(':').count() == 3);
            let has_tz = trimmed
                .split_whitespace()
                .last()
                .map(|tz| tz.len() == 5 && tz.starts_with(['+', '-']))
                .unwrap_or(false);
            if has_dow && has_month && has_year && has_time && has_tz {
                has_date_line = true;
                break;
            }
        }
    }
    assert!(
        has_date_line,
        "changelog must contain an RFC 2822 date line in the maintainer entry"
    );
}

#[test]
fn ci_deb_job_uses_dpkg_gencontrol_and_shlibdeps() {
    let ci = read_repo_file(CI_WORKFLOW);

    // The deb job must use dpkg-shlibdeps and dpkg-gencontrol
    assert!(
        ci.contains("dpkg-shlibdeps"),
        "CI deb job must call dpkg-shlibdeps"
    );
    assert!(
        ci.contains("dpkg-gencontrol"),
        "CI deb job must call dpkg-gencontrol"
    );
    assert!(
        ci.contains("dpkg-deb --build"),
        "CI deb job must call dpkg-deb --build"
    );
    assert!(ci.contains("lintian"), "CI deb job must run lintian");
}

#[test]
fn ci_deb_job_has_no_error_hiding_conditionals() {
    let ci = read_repo_file(CI_WORKFLOW);

    // Extract the deb job: from "  deb:" to the next job at the same
    // indentation level (a line starting with exactly two spaces, then a
    // job name, then ":").
    let deb_job_start = ci.find("  deb:\n").expect("deb job must exist");
    let rest = &ci[deb_job_start + 8..]; // skip "  deb:\n"
    let deb_job_end = rest
        .lines()
        .position(|line| {
            // A line at job level: exactly 2 leading spaces, non-space char, ends with ":"
            let trimmed = line.trim_start();
            line.starts_with("  ")
                && !line.starts_with("   ")
                && !trimmed.is_empty()
                && trimmed.ends_with(':')
                && !trimmed.starts_with('-')
        })
        .map(|i| {
            // Find the byte offset of the i-th line in rest
            let mut bytes = 0;
            for (idx, line) in rest.lines().enumerate() {
                if idx == i {
                    return bytes;
                }
                bytes += line.len() + 1; // +1 for newline
            }
            bytes
        })
        .unwrap_or(rest.len());
    let deb_job = &rest[..deb_job_end];

    // No `|| true` on packaging steps
    assert!(
        !deb_job.contains("|| true"),
        "CI deb job must not hide errors with || true"
    );

    // No `if [ -f ]` conditionals hiding missing artifacts in deb job
    assert!(
        !deb_job.contains("if [ -f"),
        "CI deb job must not hide missing artifacts with if [ -f ]"
    );
}
