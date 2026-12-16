//! A run of another program.

use std::process::{Command, ExitStatus};

/// A program that has ended, with what it printed.
pub struct Run {
    /// The command line, for the message of a failure.
    command: String,
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

/// Starts `command` and waits for its end. A program that ends with a failure
/// is a result like any other; only one that cannot be started fails the test.
#[track_caller]
pub fn run(command: &mut Command) -> Run {
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("cannot run {command:?}: {error}"));
    Run {
        command: format!("{command:?}"),
        status: output.status,
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

impl Run {
    /// Fails the test, with the command line and all that the program
    /// printed, when the program reported a failure.
    #[track_caller]
    pub fn passed(self) -> Self {
        assert!(
            self.status.success(),
            "{} failed, {}:\n{}",
            self.command,
            self.status,
            self.text()
        );
        self
    }

    /// All that the program printed: its output, then its errors.
    pub fn text(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}
