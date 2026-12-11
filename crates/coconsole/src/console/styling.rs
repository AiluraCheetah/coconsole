//! Styling policy: message levels, the color choice, and the
//! precedence decision over the captured terminal snapshot.

use super::terminal_capabilities::TerminalCapabilities;

/// Severity level of a text message emitted through [`Console`].
///
/// Every level is a diagnostic, never a primary result: in text mode
/// all three route to stderr (the routing table recorded in /// ). Machine-mode disposition is recorded there too and belongs
/// to, with the error document it folds into.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MessageLevel {
    /// Informational diagnostic.
    Info,
    /// Warning diagnostic: noteworthy, but not a failure.
    Warning,
    /// Error diagnostic.
    Error,
}

/// The styling policy a [`Console`] carries, supplied at
/// composition.
///
/// This is the facade-local explicit override: where it sits in the
/// precedence chain is decided here, but the invocation-level mode
/// API it will eventually be wired into belongs to P1, so
/// [`ColorChoice::Machine`] is a composition-time staging flag —
/// it guarantees this facade never styles, exactly as machine mode
/// requires, without pretending to be the mode API itself.
///
/// Precedence, highest first: machine >
/// `CLICOLOR_FORCE`/`FORCE_COLOR` > explicit override (`Always` /
/// `Never`) > `NO_COLOR` > `CLICOLOR`/`TERM` > stream capability.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum ColorChoice {
    /// No explicit override: the captured environment and the
    /// stream's terminal flag decide.
    #[default]
    Auto,
    /// Explicit override on: style whenever nothing above it in the
    /// precedence chain says otherwise.
    Always,
    /// Explicit override off: never style, unless a force variable
    /// above it in the chain says otherwise.
    Never,
    /// Machine mode, facade-local staging (see the type docs):
    /// never style, whatever the environment says.
    Machine,
}

/// Decides, for one output stream, whether the facade styles text
/// written to it: the styling precedence over the captured snapshot and
/// the facade's [`ColorChoice`]. Pure over its inputs — the
/// environment was read once into the snapshot at composition
///, so nothing here touches process globals.
///
/// Within the force slot, `CLICOLOR_FORCE` is consulted first: a
/// value other than `"0"` forces styling on. `CLICOLOR_FORCE="0"`
/// forces nothing and falls through; then a present `FORCE_COLOR`
/// decides the slot outright (`"0"` forces off — above even an
/// explicit `Always` — any other value, including empty, forces
/// on). Below the force slot, a present `NO_COLOR` (any value,
/// including empty) forces off, `CLICOLOR="0"` and `TERM="dumb"`
/// force off, and everything else falls through to the stream's
/// terminal flag.
pub(crate) fn styling_decision(
    capabilities: &TerminalCapabilities,
    choice: ColorChoice,
    stream_is_terminal: bool,
) -> bool {
    // Machine mode outranks every other signal, force variables
    // included: styling must never run in machine mode.
    if choice == ColorChoice::Machine {
        return false;
    }
    let environment = capabilities.environment();
    if environment
        .clicolor_force()
        .is_some_and(|value| value != "0")
    {
        return true;
    }
    if let Some(force_color) = environment.force_color() {
        return force_color != "0";
    }
    match choice {
        ColorChoice::Always => return true,
        ColorChoice::Never => return false,
        ColorChoice::Auto | ColorChoice::Machine => {}
    }
    if environment.no_color().is_some() {
        return false;
    }
    if environment.clicolor() == Some("0") || environment.term() == Some("dumb") {
        return false;
    }
    stream_is_terminal
}
