//! Resolved output mode and its rendering selection.

/// Output mode selected for one invocation at the execution boundary
/// Text unless a layer selects machine.
///
/// Resolution precedence, highest first: the command layer
/// (`#[command(machine = false)]`), then per-call `OutputMode`, then
/// the global `--json` flag, then the text default. The type's
/// default is [`Text`](OutputMode::Text); absence of a per-call
/// layer is not `Text` -- the existing entry points pass no layer
/// at all, so the `--json` flag still decides on those paths, while
/// an explicit sibling call with `Text` overrides the flag back to
/// text and `Machine` selects machine mode without any flag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutputMode {
    /// Human-readable text output (the default).
    #[default]
    Text,
    /// Machine-readable output: success payloads follow the
    /// return-shape truth table (no payload for
    /// `()`/`ExitCode`, verbatim native `String`, JSON payload for a
    /// JSON-capable custom [`CommandOutput`](crate::CommandOutput));
    /// failures emit the one versioned structured error document.
    Machine,
}

impl OutputMode {
    /// Whether this mode selects the machine stage of the pipeline.
    pub fn is_machine(self) -> bool {
        matches!(self, Self::Machine)
    }
}

/// Which rendering of the single pipeline an invocation selected.
///
/// Text is the default every existing entry point uses. Machine
/// rendering is the stage the structured-error document attaches to,
/// together with the success truth table: mode *activation* — resolving
/// text versus machine for one invocation — selects this rendering at
/// the execution boundary. Parse failures and help/version never reach
/// this stage in machine rendering (they stay on the text path).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PipelineRendering {
    /// Human text on stdout/stderr.
    Text,
    /// Machine rendering: a failure emits the one versioned structured
    /// error document on stderr; success emits no document.
    Machine,
}

impl From<OutputMode> for PipelineRendering {
    fn from(mode: OutputMode) -> Self {
        match mode {
            OutputMode::Text => Self::Text,
            OutputMode::Machine => Self::Machine,
        }
    }
}
