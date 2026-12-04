//! Tests of `tools/source-archive.py`, which `make source-archive` runs to
//! write the source archive of a release. Each test makes a tiny crate with
//! no dependencies in a folder under `target/`, so that cargo vendor has
//! nothing to fetch, and runs the tool on it; `tar` reads the result.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TOOL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/source-archive.py");
const ARCHIVE: &str = "sundog-2.3.4-source.tar.gz";

struct Tree {
    base: PathBuf,
    root: PathBuf,
}

impl Tree {
    /// A crate of its own workspace, with a script that must stay
    /// executable, a .gitignore like the product's, and build output and an
    /// earlier bundle that must stay out of the archive.
    fn new(test: &str) -> Self {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("source-archive")
            .join(test);
        let _ = fs::remove_dir_all(&base);
        let root = base.join("tree");
        let tree = Tree { base, root };
        tree.write(
            "Cargo.toml",
            "[package]\nname = \"tiny\"\nversion = \"2.3.4\"\nedition = \"2024\"\n\n[workspace]\n",
        );
        tree.write(
            "Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"tiny\"\nversion = \"2.3.4\"\n",
        );
        tree.write("VERSION", "2.3.4\n");
        tree.write("src/main.rs", "fn main() {}\n");
        tree.write("tools/run.sh", "#!/bin/sh\n");
        fs::set_permissions(
            tree.root.join("tools/run.sh"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        tree.write(".gitignore", "/target/\n/dist/\n/vendor/\n/.cargo/\n");
        tree.write("target/debug/junk", "build output\n");
        tree.write("dist/sundog-2.3.4.flatpak", "an earlier bundle\n");
        tree
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn out(&self) -> PathBuf {
        self.base.join("out")
    }

    fn run(&self) -> Output {
        Command::new("python3")
            .arg(TOOL)
            .arg("--root")
            .arg(&self.root)
            .arg("--output-dir")
            .arg(self.out())
            .output()
            .expect("cannot run the source archive tool")
    }

    /// The names in the archive, read by tar.
    fn listing(&self) -> Vec<String> {
        let output = Command::new("tar")
            .arg("-tzf")
            .arg(self.out().join(ARCHIVE))
            .output()
            .expect("cannot run tar");
        assert!(output.status.success());
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|line| line.trim_end_matches('/').to_string())
            .collect()
    }

    fn unpack(&self) -> PathBuf {
        let target = self.base.join("unpacked");
        fs::create_dir_all(&target).unwrap();
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(self.out().join(ARCHIVE))
            .arg("-C")
            .arg(&target)
            .status()
            .expect("cannot run tar");
        assert!(status.success());
        target.join("sundog-2.3.4")
    }
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

// In a tree that is no clone, the archive is the one new file in the output
// folder and its path is the last line printed. Under one top folder named
// for the version it holds every file that .gitignore does not hide, the
// vendored crates' folder, and a cargo config that points at that folder;
// build output, earlier bundles and the work folder are left out, the
// script keeps its mode, and no owner name or ID is kept.
#[test]
fn archive_holds_the_tree_the_crates_and_their_config() {
    let tree = Tree::new("walked");
    let output = tree.run();
    assert!(output.status.success(), "{}", text(&output));
    let files: Vec<_> = fs::read_dir(tree.out()).unwrap().collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let last = String::from_utf8_lossy(&output.stdout)
        .lines()
        .last()
        .unwrap()
        .to_string();
    assert_eq!(Path::new(&last), tree.out().join(ARCHIVE));

    let names = tree.listing();
    assert!(names.iter().all(|name| name.starts_with("sundog-2.3.4/")));
    for name in [
        "Cargo.toml",
        "Cargo.lock",
        "VERSION",
        "src/main.rs",
        "tools/run.sh",
        ".gitignore",
        "vendor",
        ".cargo/config.toml",
    ] {
        let full = format!("sundog-2.3.4/{name}");
        assert!(names.contains(&full), "{full} is not in {names:?}");
    }
    for name in &names {
        assert!(
            !name.contains("/target/") && !name.contains("/dist/"),
            "{name} is in the archive"
        );
    }
    assert!(!tree.root.join("target/source-archive").exists());

    let unpacked = tree.unpack();
    let config = fs::read_to_string(unpacked.join(".cargo/config.toml")).unwrap();
    assert!(config.contains("directory = \"vendor\""), "{config}");
    assert!(
        config.contains("replace-with = \"vendored-sources\""),
        "{config}"
    );
    let mode = fs::metadata(unpacked.join("tools/run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111, "the script lost its mode");

    let output = Command::new("tar")
        .args(["--numeric-owner", "-tvzf"])
        .arg(tree.out().join(ARCHIVE))
        .output()
        .expect("cannot run tar");
    let listing = String::from_utf8_lossy(&output.stdout);
    assert!(
        listing.lines().all(|line| line.contains(" 0/0 ")),
        "{listing}"
    );
}

// A second run replaces the archive of the same name, so the output folder
// still holds one file.
#[test]
fn a_second_run_replaces_the_archive() {
    let tree = Tree::new("again");
    assert!(tree.run().status.success());
    let output = tree.run();
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(fs::read_dir(tree.out()).unwrap().count(), 1);
}

// A tree whose VERSION does not hold a version of three numbers, with an
// optional label after a dash, fails with the reason, and nothing is written
// into the output folder. The forms tried are the near misses a hand edit
// makes: a word, two or four numbers, a leading "v" and a dash with no label.
#[test]
fn a_bad_version_fails_and_writes_nothing() {
    let tree = Tree::new("bad-version");
    for version in ["two", "2.3", "2.3.4.5", "v2.3.4", "2.3.4-"] {
        tree.write("VERSION", &format!("{version}\n"));
        let output = tree.run();
        assert!(!output.status.success(), "{version} was taken");
        assert!(text(&output).contains("VERSION"), "{}", text(&output));
        assert!(
            !tree.out().exists() || fs::read_dir(tree.out()).unwrap().count() == 0,
            "{version} left a file"
        );
    }
}

// In a clone, only the files that git tracks go into the archive: a new
// file that was never added stays out of the release. This needs git, which
// a tree that is no clone may not have, so without git the test says so and
// checks nothing.
#[test]
fn in_a_clone_only_tracked_files_are_archived() {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("git is missing, so the case of a clone is not checked");
        return;
    }
    let tree = Tree::new("clone");
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(&tree.root)
            .args(args)
            .output()
            .expect("cannot run git");
        assert!(output.status.success(), "{}", text(&output));
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    tree.write("notes.txt", "never added\n");
    let output = tree.run();
    assert!(output.status.success(), "{}", text(&output));
    let names = tree.listing();
    assert!(names.contains(&"sundog-2.3.4/src/main.rs".to_string()));
    assert!(!names.contains(&"sundog-2.3.4/notes.txt".to_string()));
}
