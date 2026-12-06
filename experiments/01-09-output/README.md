# 01.09: output normalization and stderr framing

Isolated fixture for issue #31 / POC-05. From this directory run
`cargo test --locked`, `cargo test --locked --no-default-features`,
`python3 verify.py`, and separately inspect the text-only graph with
`cargo tree --locked --no-default-features`. Use the repository's pinned
toolchain; [evidence.txt](evidence.txt) captures exercised streams and statuses.

An explicit `CommandOutput` implementation normalizes unit, status, string and
custom types; a separate `Result<T, Problem>` boundary normalizes errors.
There is no blanket overlapping trait impl; Count needs neither Display nor
Serialize, and the no-JSON build needs no serde stack. Unit/status no-payload,
specific error keys, and the case vocabulary are experiments only.

- Quiet machine stderr stays a single structured error, but loses diagnostics.
- Typed JSON-line stderr retains diagnostics even when messages contain newlines;
  callers need a frame parser and an agreed versioned protocol.
- Text-plus-JSON mixed stderr (negative control) makes whole-stream JSON parsing
  fail. Success remains direct JSON data on stdout, not a wrapper.

Consider the quiet path for callers that need one terminal error and typed
records for opt-in diagnostics; no framing choice or exit behavior is adopted
here. An injected short write can leave already-returned bytes. The closed pipe
is a subprocess fixture, not a claim of uniform signals/exit behavior across
platforms. Explicit writes bypassing the framework, richer parsers, derive
ergonomics, buffering costs, and interactive behavior remain untested.
