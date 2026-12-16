//! A make of its own for a test.

use std::path::Path;
use std::process::Command;

/// A make in `folder` that runs as if someone started it there by hand. The
/// tests themselves run under `make check`, and may run under a git hook.
/// Without the variables of those two removed, the inner make would share the
/// options and the job slots of the outer one, and a git command in it would
/// work on the repository of the hook.
pub fn make(folder: &Path) -> Command {
    let mut command = Command::new("make");
    command.arg("--no-print-directory").current_dir(folder);
    for variable in [
        "MAKEFLAGS",
        "MFLAGS",
        "MAKELEVEL",
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
    ] {
        command.env_remove(variable);
    }
    command
}
