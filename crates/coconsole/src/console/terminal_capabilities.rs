//! Terminal snapshot captured once at composition: per-role terminal
//! flags plus the styling environment.

use std::io::{self, IsTerminal};

use super::terminal_environment::TerminalEnvironment;

/// Terminal and pipe detection for the three stream roles, plus the
/// environment values styling needs: a snapshot computed once at
/// composition and carried by [`Console`].
///
/// This is distinct from the feature-availability snapshot
/// ([`CapabilityBoundary`]): it records what the attached streams
/// are — a terminal or a pipe/file — never what the framework can
/// do. Detection informs defaults only: a snapshot supplied by the
/// caller at composition wins over detection, which is why
/// [`TerminalCapabilities::new`] takes every value explicitly and
/// tests inject true/false here without touching process globals.
///
/// Only [`TerminalCapabilities::process`] reads process globals
/// (`IsTerminal` on the std handles, the styling `std::env`
/// variables), and it reads them once, at composition. Nothing
/// behind `Console` re-reads them per write.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TerminalCapabilities {
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
    stderr_is_terminal: bool,
    environment: TerminalEnvironment,
}

impl TerminalCapabilities {
    /// Creates a snapshot from explicitly supplied detection values:
    /// whether stdin, stdout and stderr are each a terminal (in
    /// role order), plus the captured styling environment.
    ///
    /// This is the injection point: production composition that has
    /// already detected its streams, and tests, supply true/false
    /// here instead of reading process globals.
    pub fn new(
        stdin_is_terminal: bool,
        stdout_is_terminal: bool,
        stderr_is_terminal: bool,
        environment: TerminalEnvironment,
    ) -> Self {
        Self {
            stdin_is_terminal,
            stdout_is_terminal,
            stderr_is_terminal,
            environment,
        }
    }

    /// Detects the snapshot from the process streams and
    /// environment: `IsTerminal` on std stdin/stdout/stderr and the
    /// five styling variables of [`TerminalEnvironment`].
    ///
    /// This is the only constructor that reads process globals, and
    /// it reads them exactly once; the resulting snapshot is then
    /// carried by value. A variable whose value is not valid
    /// Unicode counts as absent.
    pub fn process() -> Self {
        Self {
            stdin_is_terminal: io::stdin().is_terminal(),
            stdout_is_terminal: io::stdout().is_terminal(),
            stderr_is_terminal: io::stderr().is_terminal(),
            environment: TerminalEnvironment {
                no_color: std::env::var("NO_COLOR").ok(),
                term: std::env::var("TERM").ok(),
                clicolor: std::env::var("CLICOLOR").ok(),
                clicolor_force: std::env::var("CLICOLOR_FORCE").ok(),
                force_color: std::env::var("FORCE_COLOR").ok(),
            },
        }
    }

    /// Whether stdin is a terminal (rather than a pipe or file).
    pub const fn stdin_is_terminal(&self) -> bool {
        self.stdin_is_terminal
    }

    /// Whether stdout is a terminal (rather than a pipe or file).
    pub const fn stdout_is_terminal(&self) -> bool {
        self.stdout_is_terminal
    }

    /// Whether stderr is a terminal (rather than a pipe or file).
    pub const fn stderr_is_terminal(&self) -> bool {
        self.stderr_is_terminal
    }

    /// The styling environment captured beside the terminal flags.
    pub const fn environment(&self) -> &TerminalEnvironment {
        &self.environment
    }
}
