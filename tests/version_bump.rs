//! Tests of `tools/version-bump.py`, which `make version-bump` runs to set
//! the version before a release. Each test copies Cargo.toml, Cargo.lock,
//! VERSION and the metainfo file of this tree into a folder under `target/`
//! and runs the tool on the copy, so the tree itself is never changed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const METAINFO: &str = "data/io.github.elalonde.sundog.metainfo.xml";
const FILES: [&str; 4] = ["Cargo.toml", "Cargo.lock", "VERSION", METAINFO];

/// The version that the line holds between the start of its work and its
/// release. It changes when a new line starts.
const DEVELOPMENT_VERSION: &str = "0.2.0-dev";

struct Copy {
    folder: PathBuf,
}

impl Copy {
    fn new(test: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("version-bump")
            .join(test);
        let _ = fs::remove_dir_all(&folder);
        for name in FILES {
            let target = folder.join(name);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(Path::new(ROOT).join(name), target).unwrap();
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

/// The UTC date of now as `YYYY-MM-DD`, read the same way the tool reads it.
fn utc_date() -> String {
    let output = Command::new("python3")
        .args([
            "-c",
            "import datetime; print(datetime.datetime.now(datetime.timezone.utc).date())",
        ])
        .output()
        .expect("cannot run python3");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

/// The metainfo file of this tree without a releases element, as a version
/// with a label leaves it.
fn metainfo_without_releases() -> String {
    let text = original(METAINFO);
    let Some(start) = text.find("  <releases>\n") else {
        return text;
    };
    let end_tag = "  </releases>\n";
    let end = start + text[start..].find(end_tag).unwrap() + end_tag.len();
    format!("{}{}", &text[..start], &text[end..])
}

/// The metainfo file of a release of `version` on `date`: the file of a
/// development version with one releases element right before the end of
/// the component.
fn metainfo_of_release(version: &str, date: &str) -> String {
    let base = metainfo_without_releases();
    assert!(base.ends_with("\n</component>\n"), "{base}");
    base.replacen(
        "\n</component>\n",
        &format!(
            "\n  <releases>\n    <release version=\"{version}\" date=\"{date}\"/>\n  </releases>\n</component>\n"
        ),
        1,
    )
}

/// Bumps the copy to `version` and returns the metainfo file it expects,
/// with the date of the run; a run that crosses midnight in UTC may write
/// either date, and the one that the file holds is chosen.
fn bump_release(copy: &Copy, version: &str) -> String {
    let before = utc_date();
    let output = copy.bump(version);
    let after = utc_date();
    assert!(
        output.status.success(),
        "{version}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let written = copy.read(METAINFO);
    let date = if written.contains(&format!("date=\"{after}\"")) {
        after
    } else {
        before
    };
    metainfo_of_release(version, &date)
}

/// The version of the [package] table of a Cargo.toml text.
fn manifest_version(text: &str) -> String {
    let package = text.split("[package]").nth(1).unwrap();
    let package = package.split("\n[").next().unwrap();
    version_line(package)
}

/// The version of the applet's own entry of a Cargo.lock text.
fn lock_version(text: &str) -> String {
    let own = text
        .split("[[package]]")
        .find(|block| {
            block.contains("name = \"cosmic-ext-applet-sundog\"") && !block.contains("source = ")
        })
        .unwrap();
    version_line(own)
}

fn version_line(text: &str) -> String {
    text.lines()
        .find_map(|line| line.strip_prefix("version = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap()
        .to_string()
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
        .find(|block| block.contains("name = \"cosmic-ext-applet-sundog\""))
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

// A bump to the release 0.2.0 writes the version into the three version
// files and gives the metainfo file one releases element with that version
// and the UTC date of the run, right before the end of the component, with
// every other line of the file as it was.
#[test]
fn bump_of_a_release_writes_the_releases_element_with_the_date_of_the_run() {
    let copy = Copy::new("release");
    let expected = bump_release(&copy, "0.2.0");
    assert_eq!(copy.read("VERSION"), "0.2.0\n");
    assert_eq!(manifest_version(&copy.read("Cargo.toml")), "0.2.0");
    assert_eq!(lock_version(&copy.read("Cargo.lock")), "0.2.0");
    assert_eq!(copy.read(METAINFO), expected);
}

// A second bump of a release replaces the releases element of the first, so
// that the metainfo file still has one element, with the newer version.
#[test]
fn second_bump_of_a_release_replaces_the_releases_element_and_adds_none() {
    let copy = Copy::new("release-again");
    bump_release(&copy, "0.2.0");
    let expected = bump_release(&copy, "0.2.1");
    let metainfo = copy.read(METAINFO);
    assert_eq!(metainfo.matches("<releases>").count(), 1, "{metainfo}");
    assert_eq!(metainfo, expected);
    let expected = bump_release(&copy, "0.2.1");
    assert_eq!(copy.read(METAINFO), expected);
}

// A version with a label is no release: a bump to 0.2.0-dev leaves the
// metainfo file as it is, both the file of a development version and one
// that already has the releases element of an earlier release.
#[test]
fn bump_with_a_label_leaves_the_metainfo_file_as_it_is() {
    let copy = Copy::new("label");
    let output = copy.bump("0.2.0-dev");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(copy.read("VERSION"), "0.2.0-dev\n");
    assert_eq!(copy.read(METAINFO), original(METAINFO));
    bump_release(&copy, "0.2.0");
    let released = copy.read(METAINFO);
    assert!(copy.bump("0.3.0-dev").status.success());
    assert_eq!(copy.read("VERSION"), "0.3.0-dev\n");
    assert_eq!(copy.read(METAINFO), released);
}

// A metainfo file whose component has no end, or that has two releases
// elements, is refused for a release before any file is written, so the
// version files do not move ahead of the metainfo file.
#[test]
fn bump_changes_no_file_when_the_metainfo_file_cannot_be_changed() {
    let doubled = metainfo_of_release("0.1.0", "2026-01-01").replacen(
        "\n</component>\n",
        "\n  <releases>\n  </releases>\n</component>\n",
        1,
    );
    let broken = original(METAINFO).replace("</component>", "");
    for (case, metainfo) in [("no-end", broken), ("doubled", doubled)] {
        let copy = Copy::new(&format!("metainfo-{case}"));
        fs::write(copy.folder.join(METAINFO), &metainfo).unwrap();
        let output = copy.bump("0.3.0");
        assert!(!output.status.success(), "{case} passed");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("metainfo"),
            "{case}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        for name in ["Cargo.toml", "Cargo.lock", "VERSION"] {
            assert_eq!(copy.read(name), original(name), "{case} changed {name}");
        }
        assert_eq!(
            copy.read(METAINFO),
            metainfo,
            "{case} changed the metainfo file"
        );
    }
}

// Until its release the line holds its development version in Cargo.toml,
// Cargo.lock and VERSION; after the bump of the release it holds a version
// with no label.
#[test]
fn the_tree_holds_the_development_version_until_the_release() {
    let version = original("VERSION").trim_end().to_string();
    if version.contains('-') {
        assert_eq!(version, DEVELOPMENT_VERSION);
    }
    assert_eq!(manifest_version(&original("Cargo.toml")), version);
    assert_eq!(lock_version(&original("Cargo.lock")), version);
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
    let lock = copy.read("Cargo.lock").replace(
        "name = \"cosmic-ext-applet-sundog\"",
        "name = \"another-name\"",
    );
    fs::write(copy.folder.join("Cargo.lock"), &lock).unwrap();
    let output = copy.bump("0.3.0");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cargo.lock"));
    assert_eq!(copy.read("Cargo.toml"), original("Cargo.toml"));
    assert_eq!(copy.read("VERSION"), original("VERSION"));
    assert_eq!(copy.read(METAINFO), original(METAINFO));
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
