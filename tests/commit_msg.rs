//! Tests of the commit-msg hook, `hooks/commit-msg`, on made-up messages
//! under `target/`. Besides the checks of the comment lint, the hook refuses
//! a subject or body line longer than 72 characters.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// A folder of its own for one test, with a terms file that holds one
/// made-up term, so that the hook runs the same with and without the
/// project's private terms.
fn folder(test: &str) -> PathBuf {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("commit-msg")
        .join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("terms.txt"), "quillbramble\n").unwrap();
    base
}

/// Runs the hook on `message`, written as the message file of a commit.
fn hook(test: &str, message: &str) -> Output {
    let base = folder(test);
    let file = base.join("COMMIT_EDITMSG");
    fs::write(&file, message).unwrap();
    std::process::Command::new(Path::new(ROOT).join("hooks/commit-msg"))
        .arg(&file)
        .env("LINT_TERMS", base.join("terms.txt"))
        .env_remove("CI")
        .output()
        .expect("cannot run the commit-msg hook")
}

const TRAILER: &str = "Co-Authored-By: Claude <noreply@anthropic.com>";

// A subject and a body line of exactly 72 characters pass, and so do a
// longer trailer, a longer comment line and a longer line under the
// scissors line, none of which stays in the commit as text to read.
#[test]
fn lines_of_72_characters_and_long_trailers_and_comments_pass() {
    let line = "a".repeat(72);
    let long = "b".repeat(90);
    let message = format!(
        "{line}\n\n{line}\n\n{TRAILER} {long}\n# {long}\n\
         # ------------------------ >8 ------------------------\n{long}\n"
    );
    let output = hook("pass", &message);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

// A subject of 73 characters fails, and so does a body line of 73
// characters, each with the number of its line and its length.
#[test]
fn a_subject_or_body_line_of_73_characters_fails() {
    let line = "a".repeat(73);
    for (test, message, number) in [
        ("subject", format!("{line}\n\n{TRAILER}\n"), 1),
        ("body", format!("Fix it\n\nshort\n{line}\n\n{TRAILER}\n"), 4),
    ] {
        let output = hook(test, &message);
        assert!(!output.status.success(), "{test}");
        let report = String::from_utf8_lossy(&output.stderr);
        assert!(
            report.contains(&format!("line {number}: 73 characters, more than 72")),
            "{test}: {report}"
        );
    }
}
