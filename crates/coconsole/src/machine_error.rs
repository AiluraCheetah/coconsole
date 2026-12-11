//! Structured machine error document (#22 / 06.12, decision package P3).
//!
//! The facade owns the document type and its mapping from core
//! `CommandError` (D21): `coconsole-core` stays serialization-free and
//! this module builds the whole document from the core contracts. The
//! framing, schema, and governance recorded here are the P3 decision
//! (maintainer, via the stage coordinator, 2026-12-11), filed as the
//! ADR-28 proposal in `docs/decisions/` and restated in SPEC-17: in
//! machine mode a failure emits exactly one versioned JSON document as
//! the whole stderr payload, diagnostics and secondary failures fold
//! into it (D5), and the `version` field is a semver string (D20).
//!
//! Mode *activation* (how an invocation resolves to machine rendering)
//! is owned by #20; this module only defines the document, the mapping,
//! and the payload rendering the single output pipeline emits.
//!
//! The facade serializer from #49 (`serialize_json`, serde-backed) was
//! evaluated for this document during the ordered #47 -> #49 -> #48
//! integration and deliberately not adopted: it exists only under the
//! `json` feature (without serde's `derive` feature), while this
//! document must render byte-identically in both feature
//! configurations — the `machine_output` gate runs with and without
//! `json`. Adopting it would force a dual serializer path or
//! feature-gating this public type, so the deterministic
//! feature-independent serializer below stays, pinned by exact-string
//! tests in both configurations.

use std::error::Error;

use crate::core_contracts::{
    error::{CommandError, CommandErrorKind},
    lifecycle::LifecyclePhase,
    outcome::SecondaryFailure,
};

use crate::console::MessageLevel;
use crate::text_output::phase_label;

/// Failure category spelled from the existing core values.
///
/// No new taxonomy is introduced: the three spellings map one-to-one
/// from core [`CommandErrorKind`] (`invalid_usage`, `general_failure`,
/// `custom`). A custom code travels in the entry's `exit_code` field,
/// exactly as core carries it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MachineErrorKind {
    /// Core invalid usage (exit code 2).
    InvalidUsage,
    /// Core general failure (exit code 1).
    GeneralFailure,
    /// Core custom exit code; the code itself is the entry's
    /// `exit_code`, not part of the kind spelling.
    Custom,
}

impl MachineErrorKind {
    /// The document spelling of this kind.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidUsage => "invalid_usage",
            Self::GeneralFailure => "general_failure",
            Self::Custom => "custom",
        }
    }

    fn from_core(kind: CommandErrorKind) -> Self {
        match kind {
            CommandErrorKind::InvalidUsage => Self::InvalidUsage,
            CommandErrorKind::GeneralFailure => Self::GeneralFailure,
            CommandErrorKind::Custom(_) => Self::Custom,
        }
    }
}

/// One mapped failure entry: the primary error slot of the document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineError {
    kind: MachineErrorKind,
    message: String,
    exit_code: u16,
    source: Option<String>,
}

impl MachineError {
    fn from_command_error(error: &CommandError) -> Self {
        Self {
            kind: MachineErrorKind::from_core(error.kind()),
            message: error.message().to_string(),
            exit_code: error.exit_code(),
            // The decision carries `source` when the error has one: the
            // immediate source's display text, omitted entirely when
            // core holds no source.
            source: error.source().map(|source| source.to_string()),
        }
    }

    /// The failure category, spelled on the wire by
    /// [`MachineErrorKind::as_str`].
    pub fn kind(&self) -> MachineErrorKind {
        self.kind
    }

    /// The human-readable failure message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The exit code this failure maps to.
    pub fn exit_code(&self) -> u16 {
        self.exit_code
    }

    /// The immediate source's display text, when core carries a source.
    pub fn source(&self) -> Option<&str> {
        self.source.as_deref()
    }
}

/// One folded secondary failure: a failed after/finally hook (or a
/// failed phase advance) reported alongside the primary outcome.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineSecondaryFailure {
    phase: LifecyclePhase,
    kind: MachineErrorKind,
    message: String,
    exit_code: u16,
}

impl MachineSecondaryFailure {
    fn from_secondary_failure(failure: &SecondaryFailure) -> Self {
        let error = failure.error();
        Self {
            phase: failure.phase(),
            kind: MachineErrorKind::from_core(error.kind()),
            message: error.message().to_string(),
            exit_code: error.exit_code(),
        }
    }

    /// The lifecycle phase that reported this secondary failure.
    pub fn phase(&self) -> LifecyclePhase {
        self.phase
    }

    /// The failure category, spelled on the wire by
    /// [`MachineErrorKind::as_str`].
    pub fn kind(&self) -> MachineErrorKind {
        self.kind
    }

    /// The human-readable failure message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The exit code this failure maps to.
    pub fn exit_code(&self) -> u16 {
        self.exit_code
    }
}

/// One folded diagnostic: an auxiliary message carried into the
/// document instead of mixing into the machine stream (D5).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineDiagnostic {
    level: MessageLevel,
    message: String,
}

impl MachineDiagnostic {
    /// Records one diagnostic at the given level.
    pub fn new(level: MessageLevel, message: impl Into<String>) -> Self {
        Self {
            level,
            message: message.into(),
        }
    }

    /// The diagnostics level (info, warning, or error on the wire).
    pub fn level(&self) -> MessageLevel {
        self.level
    }

    /// The diagnostic text.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// The versioned structured error document emitted on stderr in
/// machine mode when an invocation fails.
///
/// ```rust
/// use coconsole::{CommandError, MachineErrorDocument};
///
/// let document =
///     MachineErrorDocument::new(Some(&CommandError::general("boom")), &[], &[]);
///
/// assert_eq!(document.version(), "1.0.0");
/// assert_eq!(
///     document.render_json(),
///     "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
///      \"message\":\"boom\",\"exit_code\":1},\
///      \"secondary_failures\":[],\"diagnostics\":[]}"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineErrorDocument {
    error: Option<MachineError>,
    secondary_failures: Vec<MachineSecondaryFailure>,
    diagnostics: Vec<MachineDiagnostic>,
}

impl MachineErrorDocument {
    /// The initial schema version, a semver string (D20).
    ///
    /// Governance (P3): a major bump removes, renames, or retypes a
    /// field; a minor bump adds optional fields; a patch changes no
    /// shape. Consumers tolerate unknown fields, which is what makes
    /// additive minor changes safe within a major version.
    pub const VERSION: &'static str = "1.0.0";

    /// Builds the document from the primary failure (if any), the
    /// retained secondary failures in deterministic execution order,
    /// and the diagnostics folded into this invocation's document.
    ///
    /// Pass `None` as the primary when no primary failure exists but
    /// secondaries do: the document then carries `"error":null` and
    /// the first secondary fixes the exit status (SPEC-15, #209).
    pub fn new(
        primary: Option<&CommandError>,
        secondary: &[SecondaryFailure],
        diagnostics: &[MachineDiagnostic],
    ) -> Self {
        Self {
            error: primary.map(MachineError::from_command_error),
            secondary_failures: secondary
                .iter()
                .map(MachineSecondaryFailure::from_secondary_failure)
                .collect(),
            diagnostics: diagnostics.to_vec(),
        }
    }

    /// The schema version of this document (see [`Self::VERSION`]).
    pub fn version(&self) -> &'static str {
        Self::VERSION
    }

    /// The mapped primary failure, or `None` when the invocation had
    /// no primary failure (rendered as `"error":null`).
    pub fn error(&self) -> Option<&MachineError> {
        self.error.as_ref()
    }

    /// The folded secondary failures, in deterministic execution order.
    pub fn secondary_failures(&self) -> &[MachineSecondaryFailure] {
        &self.secondary_failures
    }

    /// The folded diagnostics.
    pub fn diagnostics(&self) -> &[MachineDiagnostic] {
        &self.diagnostics
    }

    /// Renders the JSON payload: exactly one compact JSON object.
    ///
    /// The payload carries no trailing newline; the single output
    /// pipeline owns framing and terminates the document once on
    /// stderr, so the whole stderr stream in machine mode is this one
    /// parseable document.
    pub fn render_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\"version\":");
        push_json_string(&mut out, Self::VERSION);
        out.push_str(",\"error\":");
        match &self.error {
            Some(error) => push_error(&mut out, error),
            None => out.push_str("null"),
        }
        out.push_str(",\"secondary_failures\":[");
        for (index, failure) in self.secondary_failures.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str("{\"phase\":");
            push_json_string(&mut out, phase_label(failure.phase));
            out.push_str(",\"kind\":");
            push_json_string(&mut out, failure.kind.as_str());
            out.push_str(",\"message\":");
            push_json_string(&mut out, &failure.message);
            out.push_str(",\"exit_code\":");
            out.push_str(&failure.exit_code.to_string());
            out.push('}');
        }
        out.push_str("],\"diagnostics\":[");
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str("{\"level\":");
            push_json_string(&mut out, level_label(diagnostic.level));
            out.push_str(",\"message\":");
            push_json_string(&mut out, &diagnostic.message);
            out.push('}');
        }
        out.push_str("]}");
        out
    }
}

fn push_error(out: &mut String, error: &MachineError) {
    out.push_str("{\"kind\":");
    push_json_string(out, error.kind.as_str());
    out.push_str(",\"message\":");
    push_json_string(out, &error.message);
    out.push_str(",\"exit_code\":");
    out.push_str(&error.exit_code.to_string());
    if let Some(source) = &error.source {
        out.push_str(",\"source\":");
        push_json_string(out, source);
    }
    out.push('}');
}

/// Lowercase label naming a diagnostics level on the wire.
fn level_label(level: MessageLevel) -> &'static str {
    match level {
        MessageLevel::Info => "info",
        MessageLevel::Warning => "warning",
        MessageLevel::Error => "error",
    }
}

/// Appends `text` as one JSON string literal: quotes, backslash, and
/// the named control escapes are escaped, other control characters
/// use `\u00XX`, and all remaining characters (including non-ASCII)
/// pass through as UTF-8.
fn push_json_string(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ch if ch < ' ' => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}
