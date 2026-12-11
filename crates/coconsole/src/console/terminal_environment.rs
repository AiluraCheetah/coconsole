//! Terminal-environment snapshot values (06.06, #15).
//!
//! Split out of `console.rs` for the file-size threshold; the
//! public path stays `crate::console::TerminalEnvironment`.

/// The environment values styling needs, captured once at
/// composition: `NO_COLOR`, `TERM`, `CLICOLOR`, `CLICOLOR_FORCE` and
/// `FORCE_COLOR` (SPEC-16, substage 06.06 / #15).
///
/// Each value is the variable's raw value; precedence over them is
/// decided by styling (06.07, `styling_decision`), not here.
/// `None` means the variable
/// was absent — or, on the process path, was not valid Unicode —
/// while `Some("")` is a present-but-empty variable and stays
/// distinct from absent, because presence itself carries meaning
/// (for example for `NO_COLOR`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TerminalEnvironment {
    pub(super) no_color: Option<String>,
    pub(super) term: Option<String>,
    pub(super) clicolor: Option<String>,
    pub(super) clicolor_force: Option<String>,
    pub(super) force_color: Option<String>,
}

impl TerminalEnvironment {
    /// Creates an environment snapshot from the five styling
    /// variables, in the order `no_color`, `term`, `clicolor`,
    /// `clicolor_force`, `force_color`.
    pub fn new(
        no_color: Option<String>,
        term: Option<String>,
        clicolor: Option<String>,
        clicolor_force: Option<String>,
        force_color: Option<String>,
    ) -> Self {
        Self {
            no_color,
            term,
            clicolor,
            clicolor_force,
            force_color,
        }
    }

    /// The `NO_COLOR` value, when the variable is present.
    pub fn no_color(&self) -> Option<&str> {
        self.no_color.as_deref()
    }

    /// The `TERM` value, when the variable is present.
    pub fn term(&self) -> Option<&str> {
        self.term.as_deref()
    }

    /// The `CLICOLOR` value, when the variable is present.
    pub fn clicolor(&self) -> Option<&str> {
        self.clicolor.as_deref()
    }

    /// The `CLICOLOR_FORCE` value, when the variable is present.
    pub fn clicolor_force(&self) -> Option<&str> {
        self.clicolor_force.as_deref()
    }

    /// The `FORCE_COLOR` value, when the variable is present.
    pub fn force_color(&self) -> Option<&str> {
        self.force_color.as_deref()
    }
}
