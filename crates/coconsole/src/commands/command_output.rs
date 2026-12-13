//! Custom command output via the facade-owned [`CommandOutput`] trait.
//!
//! The trait lives in the facade: core (`coconsole-core`) stays
//! free of rendering and serialization, and one trait avoids duplicate
//! text/JSON implementations per custom type. Custom types render text
//! always; JSON capability is the associated constant
//! [`CommandOutput::JSON_CAPABLE`], consultable on the type before any
//! handler runs. The derive that may generate implementations is
//! separate work and is unconditional; this module adds no derive.

/// Rendering contract for a custom command output type.
///
/// A handler (or the output pipeline) renders a custom value through
/// this trait instead of a parallel manual output API: text rendering
/// is always available, JSON rendering is reported by the associated
/// constant [`JSON_CAPABLE`](CommandOutput::JSON_CAPABLE).
///
/// ```rust
/// use coconsole::CommandOutput;
///
/// struct Count(u32);
///
/// impl CommandOutput for Count {
/// fn render_text(&self) -> Option<String> {
/// Some(format!("count: {}", self.0))
/// }
/// }
///
/// // Capability is queryable on the type, before any handler runs and
/// // without an instance: text-only by default.
/// assert!(!<Count as CommandOutput>::JSON_CAPABLE);
/// assert_eq!(Count(3).render_text().as_deref(), Some("count: 3"));
/// assert_eq!(Count(3).render_json(), None);
/// ```
///
/// Returning a custom type from a handler additionally requires
/// preservation at the pipeline boundary. The `CommandOutput`
/// derive generates it, so a derived type needs no further code
/// in any return shape; a hand-written implementation of this
/// trait keeps its manual preservation implementation through
/// the internal seam.
pub trait CommandOutput {
    /// Whether this type can render a JSON payload.
    ///
    /// Defaults to `false`: a text-only type implements only
    /// [`render_text`](CommandOutput::render_text) and needs no
    /// serialization dependency. The constant is associated, so mode
    /// wiring can consult it as `<T as CommandOutput>::JSON_CAPABLE`
    /// before constructing a value or running a handler; it is the
    /// single capability declaration the machine-mode guard and the
    /// JSON payload capture both read.
    ///
    /// A type that sets this to `true` must return `Some` from
    /// [`render_json`](CommandOutput::render_json).
    const JSON_CAPABLE: bool = false;

    /// Renders the text payload, or `None` for a silent output.
    ///
    /// The returned text is the payload only: framing and the single
    /// terminating newline are the text pipeline's job (see the
    /// normalization stage in `text_output`), so implementations return
    /// the text with or without a trailing newline and never both the
    /// payload and its framing.
    fn render_text(&self) -> Option<String>;

    /// Renders the serialized JSON payload, or `None` for no payload.
    ///
    /// The default is `None`, matching a text-only type. The method is
    /// unconditional and returns already-serialized text, so no serde
    /// type appears in this trait's signature: a text-only build never
    /// pulls a serializer into the graph, and an unconditional derive
    /// generates the same implementation in every feature
    /// combination. Consuming this payload for machine output remains
    /// behind the facade `json` feature; this trait only
    /// expresses the capability and the payload.
    fn render_json(&self) -> Option<String> {
        None
    }
}

/// Serializes a JSON-capable derived output to its JSON payload.
///
/// Generated-code entry for the unconditional `CommandOutput`
/// derive under `#[coconsole(json)]`: the serializer exists only
/// under the facade `json` feature, so a JSON-opted type compiled
/// without that feature fails to compile rather than silently
/// degrading to text. A serialization failure panics instead of
/// returning `None`: a JSON-capable type must supply a payload,
/// and a failing `Serialize` implementation is a bug in that
/// implementation, not a silent no-payload outcome. Types
/// serialized through a plain serde derive over standard fields
/// do not fail.
#[cfg(feature = "json")]
pub fn serialize_json<T: serde_core::Serialize>(value: &T) -> Option<String> {
    Some(serde_json::to_string(value).expect("failed to serialize CommandOutput JSON payload"))
}
