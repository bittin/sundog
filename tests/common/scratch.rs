//! Folders and files that a test makes for itself.

use std::path::{Path, PathBuf};

/// A new, empty folder `name` under the build's `target/tmp/`. Tests run at
/// the same time, so each of them uses a name of its own.
#[track_caller]
pub fn scratch(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).unwrap();
    }
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Writes `text` to the file `path` and makes the folders it is in.
#[track_caller]
pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text)
        .unwrap_or_else(|error| panic!("cannot write {}: {error}", path.display()));
}
