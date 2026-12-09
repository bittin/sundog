//! The languages of the applet: the crates that load its Fluent catalogs.

use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(file: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(file))
        .unwrap_or_else(|error| panic!("cannot read {file}: {error}"))
}

/// The three crates that load and check the catalogs, each with the version
/// requirement that libcosmic declares for it at the pinned commit. The
/// applet uses the same crates as libcosmic, so a version outside these
/// requirements would put a second copy of a crate into the tree.
const CRATES: [(&str, &str); 3] = [
    ("i18n-embed", "0.16.0"),
    ("i18n-embed-fl", "0.10"),
    ("rust-embed", "8.13.0"),
];

/// The value of a dependency line of Cargo.toml, as `name = <value>`.
fn dependency(manifest: &str, name: &str) -> String {
    let lines: Vec<&str> = manifest
        .lines()
        .filter(|line| line.starts_with(&format!("{name} = ")))
        .collect();
    assert_eq!(lines.len(), 1, "Cargo.toml has not one line for {name}");
    lines[0][name.len() + 3..].to_owned()
}

/// The versions that Cargo.lock holds for a package.
fn locked_versions(lock: &str, name: &str) -> Vec<String> {
    let mut versions = Vec::new();
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line == format!("name = \"{name}\"") {
            let version = lines.next().unwrap();
            let version = version.strip_prefix("version = \"").unwrap();
            versions.push(version.trim_end_matches('"').to_owned());
        }
    }
    versions
}

/// Whether a version meets a caret requirement as Cargo reads a plain
/// version: at least the requirement, and the same first number that is not
/// zero, or the same first two numbers when the first is zero.
fn meets(version: &str, requirement: &str) -> bool {
    let parse = |text: &str| -> Vec<u64> { text.split('.').map(|n| n.parse().unwrap()).collect() };
    let have = parse(version);
    let mut want = parse(requirement);
    want.resize(3, 0);
    let fixed = if want[0] == 0 { 2 } else { 1 };
    have[..fixed] == want[..fixed] && have >= want
}

// Each of the three crates is pinned in Cargo.toml with `=` at the one
// version that Cargo.lock holds for it, that version meets libcosmic's
// requirement, the Fluent loader is asked for with only its Fluent feature,
// and the third-party notices list the crate with its licence.
#[test]
fn the_crates_of_the_catalogs_are_pinned_at_the_locked_versions() {
    let manifest = read("Cargo.toml");
    let lock = read("Cargo.lock");
    let notices = read("THIRD-PARTY.md");
    for (name, requirement) in CRATES {
        let versions = locked_versions(&lock, name);
        assert_eq!(versions.len(), 1, "Cargo.lock holds {name} as {versions:?}");
        let version = &versions[0];
        assert!(
            meets(version, requirement),
            "{name} {version} is outside libcosmic's requirement {requirement}"
        );
        let pin = format!("\"={version}\"");
        let value = dependency(&manifest, name);
        if name == "i18n-embed" {
            assert_eq!(
                value,
                format!(
                    "{{ version = {pin}, default-features = false, features = [\"fluent-system\"] }}"
                )
            );
        } else {
            assert_eq!(value, pin, "Cargo.toml does not pin {name}");
        }
        let row = format!("| {name} | {version} | MIT | crates.io |");
        assert!(notices.contains(&row), "THIRD-PARTY.md lacks the row {row}");
    }
}

// The reading of a requirement: a version below it or with another leading
// number fails, the same or a later compatible version passes.
#[test]
fn a_version_meets_a_requirement_as_cargo_reads_it() {
    assert!(meets("0.10.1", "0.10"));
    assert!(meets("8.14.0", "8.13.0"));
    assert!(!meets("8.12.9", "8.13.0"));
    assert!(!meets("0.11.0", "0.10"));
    assert!(!meets("9.0.0", "8.13.0"));
}
