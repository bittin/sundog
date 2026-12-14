//! Tests of the `lint-a` stage of `make check`, `tools/lint-a.sh`, on small
//! made-up trees under `target/`. The stage reads comments and docs for
//! internal IDs and other process wording, and every file for the private
//! terms. The recorded answers and computed results under `tests/data/` are
//! not prose, so only the private terms are looked for there.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// A made-up private term, written to the tree's own terms file.
const TERM: &str = "quillbramble";

struct Tree {
    root: PathBuf,
}

impl Tree {
    /// A new tree with the pattern file of the product and a terms file that
    /// holds `TERM`, outside the tree.
    fn new(test: &str) -> Self {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("lint-a")
            .join(test);
        let _ = fs::remove_dir_all(&base);
        let root = base.join("tree");
        fs::create_dir_all(root.join("tools")).unwrap();
        fs::copy(
            Path::new(ROOT).join("tools/lint-a-patterns.txt"),
            root.join("tools/lint-a-patterns.txt"),
        )
        .unwrap();
        fs::write(base.join("terms.txt"), format!("{TERM}\n")).unwrap();
        Tree { root }
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn lint(&self) -> Output {
        Command::new(Path::new(ROOT).join("tools/lint-a.sh"))
            .arg(&self.root)
            .env("LINT_TERMS", self.root.parent().unwrap().join("terms.txt"))
            .env_remove("CI")
            .output()
            .expect("cannot run lint A")
    }
}

fn report(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A geocoder field name, which has the shape of an internal ID. It is put
/// together at run time so that this file itself holds no such word.
fn admin_field() -> String {
    format!("admin{}", 1)
}

// A recorded answer under tests/data that holds the geocoder's field name
// passes; the same answer with a private term in it fails, naming the file.
#[test]
fn recorded_answers_are_read_for_private_terms_only() {
    let tree = Tree::new("data");
    let answer = format!(
        "{{\"name\": \"Denver\", \"{}\": \"Colorado\"}}\n",
        admin_field()
    );
    tree.write("tests/data/geo/denver.json", &answer);
    let output = tree.lint();
    assert!(output.status.success(), "{}", report(&output));

    tree.write(
        "tests/data/geo/denver.json",
        &answer.replace("Colorado", TERM),
    );
    let output = tree.lint();
    assert!(!output.status.success());
    let text = report(&output);
    assert!(text.contains("tests/data/geo/denver.json"), "{text}");
    assert!(text.contains("private term"), "{text}");
}

// A catalog of another language is not read at all: a private term and an
// internal-ID shape in the German and the Esperanto catalogs, in the catalog
// folder and among the test data, pass. The same words in the English
// catalog fail, naming it, so English is still read in full.
#[test]
fn only_the_english_catalog_is_read() {
    let tree = Tree::new("catalogs");
    let english = "hour-now = Now\n";
    let foreign = format!("# {}\nhour-now = {TERM}\n", admin_field());
    tree.write("i18n/en/sundog.ftl", english);
    tree.write("i18n/de/sundog.ftl", &foreign);
    tree.write("tests/data/loc/eo/sundog.ftl", &foreign);
    let output = tree.lint();
    assert!(output.status.success(), "{}", report(&output));

    tree.write("i18n/en/sundog.ftl", &format!("{english}{foreign}"));
    let output = tree.lint();
    assert!(!output.status.success());
    let text = report(&output);
    assert!(text.contains("i18n/en/sundog.ftl"), "{text}");
    assert!(!text.contains("i18n/de/"), "{text}");
}

// Both copies of the third-party notices hold licence texts word for word,
// with numbered sections in them: each passes with such a text, and each
// still fails with a private term in it.
#[test]
fn both_notices_files_are_read_for_private_terms_only() {
    for name in ["THIRD-PARTY.md", "THIRD-PARTY-NOTICES"] {
        let tree = Tree::new(name);
        let text = "Distributed under the licence, Section 2 of which applies.\n";
        tree.write(name, text);
        let output = tree.lint();
        assert!(output.status.success(), "{name}: {}", report(&output));

        tree.write(name, &format!("{text}{TERM}\n"));
        let output = tree.lint();
        assert!(
            !output.status.success(),
            "{name} passed with a private term"
        );
        assert!(report(&output).contains(name), "{}", report(&output));
    }
}

// The same field name outside tests/data, in a doc file, is read as prose
// and fails, so the exception covers the recorded answers only.
#[test]
fn the_same_word_in_a_doc_fails() {
    let tree = Tree::new("doc");
    tree.write(
        "docs/notes.md",
        &format!("The {} field holds the state.\n", admin_field()),
    );
    let output = tree.lint();
    assert!(!output.status.success(), "{}", report(&output));
}

// A comment in the code that names a unit of the process fails.
#[test]
fn a_comment_with_a_unit_id_fails() {
    let tree = Tree::new("comment");
    tree.write("src/main.rs", "fn main() {}\n");
    let output = tree.lint();
    assert!(output.status.success(), "{}", report(&output));

    let unit = format!("p{}i{}", 1, 1);
    tree.write(
        "src/main.rs",
        &format!("// Written for {unit}.\nfn main() {{}}\n"),
    );
    let output = tree.lint();
    assert!(!output.status.success());
    let text = report(&output);
    assert!(text.contains("src/main.rs:1"), "{text}");
}

// A file with a NUL byte, such as a picture, is no text: a unit ID among its
// bytes passes, while the same bytes without the NUL fail, naming the file.
// A private term in the path of such a file still fails.
#[test]
fn a_file_with_a_nul_byte_is_checked_by_its_path_only() {
    let tree = Tree::new("binary");
    let unit = format!("p{}i{}", 1, 1);
    tree.write("docs/picture.png", &format!("\u{89}PNG\0 {unit} \n"));
    let output = tree.lint();
    assert!(output.status.success(), "{}", report(&output));

    tree.write("docs/picture.png", &format!("PNG {unit} \n"));
    let output = tree.lint();
    assert!(!output.status.success());
    let text = report(&output);
    assert!(text.contains("docs/picture.png:1"), "{text}");

    fs::remove_file(tree.root.join("docs/picture.png")).unwrap();
    tree.write(&format!("docs/{TERM}.png"), "\u{89}PNG\0\n");
    let output = tree.lint();
    assert!(!output.status.success());
    let text = report(&output);
    assert!(text.contains("private term in the path"), "{text}");
}

// A README line that names the folder of the translated catalogs passes,
// although the folder's name has the shape of a unit ID; a unit of the
// process named on the next line still fails, naming that line.
#[test]
fn the_catalog_folder_in_a_doc_passes() {
    let tree = Tree::new("catalog-folder");
    let line = "Each language is the file `i18n/<tag>/sundog.ftl`.\n";
    tree.write("README.md", line);
    let output = tree.lint();
    assert!(output.status.success(), "{}", report(&output));

    let unit = format!("p{}i{}", 1, 1);
    tree.write("README.md", &format!("{line}Written for {unit}.\n"));
    let output = tree.lint();
    assert!(!output.status.success());
    let text = report(&output);
    assert!(text.contains("README.md:2"), "{text}");
}
