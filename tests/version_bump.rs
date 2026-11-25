//! Tests of `tools/version-bump.py`, which `make version-bump` runs to set
//! the version before a release. Each test copies Cargo.toml, Cargo.lock and
//! VERSION of this tree into a folder under `target/` and runs the tool on
//! the copy, so the tree itself is never changed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const FILES: [&str; 3] = ["Cargo.toml", "Cargo.lock", "VERSION"];

struct Copy {
    folder: PathBuf,
}

impl Copy {
    fn new(test: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("version-bump")
            .join(test);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        for name in FILES {
            fs::copy(Path::new(ROOT).join(name), folder.join(name)).unwrap();
        }
        Copy { folder }
    }

    fn bump(&self, version: &str) -> Output {
        Command::new("python3")
            .arg(Path::new(ROOT).join("tools/version-bump.py"))
            .arg(version)
            .arg("--root")
            .arg(&self.folder)
            .output()
            .expect("cannot run the version tool")
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join(name)).unwrap()
    }
}

fn original(name: &str) -> String {
    fs::read_to_string(Path::new(ROOT).join(name)).unwrap()
}

/// The lines in which two texts differ, as (old, new) pairs.
fn changed_lines(old: &str, new: &str) -> Vec<(String, String)> {
    assert_eq!(old.lines().count(), new.lines().count(), "lines were added");
    old.lines()
        .zip(new.lines())
        .filter(|(a, b)| a != b)
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

// A bump to 0.1.0 writes the version into VERSION, changes the version line
// of the [package] table and the version line of the applet's own lock
// entry, and changes no other line of either file.
#[test]
fn bump_sets_the_version_in_all_three_files_and_nothing_else() {
    let copy = Copy::new("sets");
    let output = copy.bump("0.1.0");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(copy.read("VERSION"), "0.1.0\n");
    let old_version = original("VERSION").trim_end().to_string();
    let expected = vec![(
        format!("version = \"{old_version}\""),
        "version = \"0.1.0\"".to_string(),
    )];
    if old_version != "0.1.0" {
        assert_eq!(
            changed_lines(&original("Cargo.toml"), &copy.read("Cargo.toml")),
            expected
        );
        assert_eq!(
            changed_lines(&original("Cargo.lock"), &copy.read("Cargo.lock")),
            expected
        );
    }
    let lock = copy.read("Cargo.lock");
    let own = lock
        .split("[[package]]")
        .find(|block| block.contains("name = \"cosmic-applet-sundog\""))
        .unwrap();
    assert!(own.contains("version = \"0.1.0\"\n"), "{own}");
}

// A second bump to the version the files already hold changes no byte, so
// a release that is made again finds nothing new to commit.
#[test]
fn bump_to_the_same_version_changes_nothing() {
    let copy = Copy::new("again");
    assert!(copy.bump("0.2.0-dev").status.success());
    let before: Vec<String> = FILES.iter().map(|name| copy.read(name)).collect();
    assert!(copy.bump("0.2.0-dev").status.success());
    let after: Vec<String> = FILES.iter().map(|name| copy.read(name)).collect();
    assert_eq!(before, after);
}

// A version that is not three numbers with an optional label, or no
// version at all, fails with a line that names the form, and every file
// stays as it was.
#[test]
fn bump_refuses_a_version_of_another_form_and_changes_no_file() {
    let copy = Copy::new("refuses");
    for version in ["", "0.1", "v0.1.0", "0.1.0.1", "0.1.0-", "0.1.0 ", "1.x.0"] {
        let output = copy.bump(version);
        assert!(!output.status.success(), "{version:?} passed");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("is not a version"),
            "{version:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        for name in FILES {
            assert_eq!(
                copy.read(name),
                original(name),
                "{version:?} changed {name}"
            );
        }
    }
}

// A lock with no entry of the applet's own is refused before any file is
// written, so Cargo.toml and VERSION do not move ahead of the lock.
#[test]
fn bump_changes_no_file_when_the_lock_has_no_own_entry() {
    let copy = Copy::new("no-entry");
    let lock = copy
        .read("Cargo.lock")
        .replace("name = \"cosmic-applet-sundog\"", "name = \"another-name\"");
    fs::write(copy.folder.join("Cargo.lock"), &lock).unwrap();
    let output = copy.bump("0.3.0");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cargo.lock"));
    assert_eq!(copy.read("Cargo.toml"), original("Cargo.toml"));
    assert_eq!(copy.read("VERSION"), original("VERSION"));
    assert_eq!(copy.read("Cargo.lock"), lock);
}

// make version-bump hands the VERSION variable to the tool, and with no
// variable the tool is called with an empty version, which it refuses.
#[test]
fn make_version_bump_runs_the_tool_with_the_variable() {
    let output = Command::new("make")
        .args([
            "--dry-run",
            "--no-print-directory",
            "version-bump",
            "VERSION=0.4.0",
        ])
        .current_dir(ROOT)
        .env_remove("MAKEFLAGS")
        .env_remove("MFLAGS")
        .env_remove("MAKELEVEL")
        .output()
        .expect("cannot run make");
    assert!(output.status.success(), "make has no target version-bump");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.lines()
            .any(|line| line.trim() == "python3 tools/version-bump.py \"0.4.0\""),
        "{text}"
    );
}
