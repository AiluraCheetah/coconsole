# ADR-28: Structured machine error document

## Status

Accepted. The framing and schema below were decided by the
maintainer via the stage coordinator on 2026-12-11 (decision
package P3 for substages 06.12–06.14); acceptance of this record
as written is recorded for issue #86 on 2026-12-12, through the
[change process](change-process.md). The normative text
([SPEC-17](../specifications/runtime-and-io.md#spec-17)) is
revised in that same change. This record supersedes nothing;
plan 06's earlier "ADR-15 machine protocol" name was only a plan
label, and ADR-15 remains in force.

Provenance: the framing and schema below were decided by the
maintainer via the stage coordinator on 2026-12-11 (decision
package P3 for substages 06.12–06.14), after the evidence state in
[POC-05](../specifications/open-evidence.md#poc-05) was confirmed
from committed docs. Plan 06 named this package "ADR-15 machine
protocol"; that number is already the accepted lifecycle-hooks
record in this register, so this proposal takes the next unused
identifier and supersedes nothing.

## Context

Machine consumers need failures on stderr in one parseable shape,
while stderr is also the diagnostics channel
([POC-05](../specifications/open-evidence.md#poc-05), open
conflict). The decisions already recorded for this package are:
diagnostics and secondary failures fold into the versioned error
document (D5; the SPEC-16 routing table), the version is a semver
string field (D20), and the facade owns the document type and its
mapping from core `CommandError` while core stays free of
serialization (D21). SPEC-17 sends structured errors to stderr
but leaves the error object shape open; issue #22 (06.12) owns
the document type, mapping, and emission.

## Decision

In machine mode, a failing invocation emits exactly one versioned
JSON document as the whole stderr payload: one compact JSON
object, terminated by exactly one newline by the output pipeline.
A consumer reads all of stderr and parses it once. No other
framework write reaches stderr in that invocation, so diagnostics
and secondary failures fold into the document rather than
appearing as separate lines.

The document shape (field order is the serialization order the
facade emits; consumers must tolerate unknown fields):

```json
{
  "version": "1.0.0",
  "error": {
    "kind": "general_failure",
    "message": "handler failed",
    "exit_code": 1,
    "source": "underlying cause"
  },
  "secondary_failures": [
    {
      "phase": "finally",
      "kind": "custom",
      "message": "cleanup failed",
      "exit_code": 7
    }
  ],
  "diagnostics": [
    { "level": "warning", "message": "heads up" }
  ]
}
```

- `version` is a semver string, initially `1.0.0` (D20).
- `error` is the mapped primary `CommandError`, or `null` when no
  primary failure exists but secondary failures do. `kind` spells
  the existing core values with no new taxonomy: `invalid_usage`
  (core exit 2), `general_failure` (core exit 1), and `custom`
  (the code itself travels in `exit_code`). `source` is the
  immediate source's display text and is present only when core
  carries a source.
- `secondary_failures` holds one entry per retained secondary
  failure in deterministic execution order (after hooks in reverse
  registration order, then finally hooks), each with `phase`
  (`after`/`finally` here; the phase spelling is the pipeline's
  existing lowercase phase label), `kind`, `message`, and
  `exit_code` mapped like the primary.
- `diagnostics` holds folded diagnostics as `{level, message}`
  entries, level spelled `info`, `warning`, or `error`.
- Both arrays are always present, empty when nothing folded.

Folding and status (SPEC-15 precedence #209 unchanged): a document
is emitted only on failure — a primary failure, or any secondary
failure with no primary (then `error` is `null` and the first
secondary fixes the exit status). Success emits no document, and
machine-mode diagnostics are suppressed on success (SPEC-16
routing table), because successful payloads carry no mandatory
envelope (SPEC-17). Parse failures (exit 2) and help/version stay
on the text path exactly as the SPEC-16 activation proposal
records; machine documents are for selected-leaf dispatch
failures. An out-of-range custom code (core range validation is
06.14 work) collapses to general failure after the document has
been reported, never as a second stderr line: stderr stays the
one parseable document even then.

Semver governance for the document: a major bump removes,
renames, or retypes a field (or changes the framing or a kind
spelling); a minor bump adds optional fields; a patch changes no
shape. Unknown-field tolerance by consumers is the base that
makes additive minor changes safe within a major version.

The facade owns the document type, the mapping, and a
deterministic serializer (no dependency is added to any crate;
core remains serialization-free, D21). The serializer renders
the payload object only; the single output pipeline owns the
one trailing newline, mirroring the existing payload/framing
split in `CommandOutput` rendering. Mode activation — resolving
text versus machine for one invocation — is package P1/#20 and
is not decided here; the emission attaches to the pipeline's
rendering stage behind that resolution.

## Rationale

One whole-stream document is the only framing under which
the #22 acceptance case — a failing handler plus two failing
finalizers yielding one parseable folded document — and D5's
folding rule both hold: every failure fact of the invocation is
in the single parse, with no delimiter protocol to invent and no
diagnostic able to corrupt the parse. Folding also preserves the
secondary failures that text mode reports as separate lines
(#209) without losing their phase, kind, or exit code.

## Alternatives

- **NDJSON records** (one JSON object per failure/diagnostic
  line): still requires a record-tagging convention to tell
  primaries from secondaries and diagnostics apart, and the
  stage-06 design record already rejected tagged JSON records
  under D5. Streaming is also not needed: output commits only
  after finalization (SPEC-15), so no record can be exposed
  earlier than the document.
- **Framed diagnostics protocol** (delimiters or prefixes around
  diagnostic text): POC-05 listed strict framing as a candidate,
  but any framing that keeps plain diagnostic text on stderr
  breaks the one-parse whole-stream property and reinvents a
  protocol the folded schema makes unnecessary.
- **Suppressing machine diagnostics**: rejected under D5;
  secondary failures are failure facts (#209), not auxiliary
  noise, and must survive machine rendering.

## Consequences

- The facade gains `MachineErrorDocument` (with `MachineError`,
  `MachineSecondaryFailure`, `MachineDiagnostic`, and
  `MachineErrorKind`), owned next to the pipeline in
  `crates/coconsole/src/machine_error.rs`; core is unchanged.
- The pipeline gains a crate-private rendering selection whose
  machine branch builds the document from the primary outcome,
  secondaries, and the folded diagnostics it is handed. Today
  every entry point selects text; #20's activation wiring passes
  the resolved rendering. Capturing handler `Console` messages
  into the invocation's folded diagnostics rides that same
  activation wiring (invocation-scoped facade state), so until
  then the pipeline passes no diagnostics of its own — the
  document carries them from the caller that collected them.
- Machine-mode success payloads per return shape remain package
  P2/06.11 (#20); this decision covers only the error document
  and its folding.
- SPEC-17 records this shape normatively under this Accepted
  ADR, revised in the acceptance change (#86); the implemented
  facade types implement that contract.

## References

- Issue #22 (06.12 structured errors); plan 06 substages
  06.12–06.13 and decision package P3.
- [SPEC-17](../specifications/runtime-and-io.md#spec-17)
  (structured errors on stderr; shape decided here),
  [SPEC-16](../specifications/runtime-and-io.md#spec-16) routing
  table (D5), [SPEC-15](../specifications/runtime-and-io.md#spec-15)
  secondary-failure precedence (#209).
- [POC-05](../specifications/open-evidence.md#poc-05) (framing
  evidence; neither framing was approved there).

## Evidence

- `cargo test -p coconsole --features json --test machine_output
  --locked` (9 cases): version pin, kind/exit-code mapping for
  all three core kinds, source presence rule, the
  handler-plus-two-finalizers folded document, the `error:null`
  secondary-only document, diagnostics folding, and JSON
  escaping.
- Pipeline unit tests in `crates/coconsole/src/machine_rendering_tests.rs`
  (`machine_failure_writes_one_versioned_document_and_keeps_primary_code`,
  `machine_secondaries_without_primary_emit_null_error_and_first_secondary_code`,
  `machine_out_of_range_custom_code_collapses_to_failure_after_one_document`,
  `machine_success_without_failures_emits_no_document`): machine failure writes
  the document once to stderr with stdout untouched, success payload still
  reaches stdout, and status precedence is preserved.
- Acceptance recorded for issue #86 on 2026-12-12 (explicit
  maintainer review, per the change process); the #20 activation
  wiring that selects machine rendering for a resolved invocation
  landed with #22/#23 at ordered-merge integration.

## Addendum — ratification record (2026-12-11, #23 / 06.13)

Recorded with the fusion of issue #23 (06.13) into main: the
maintainer, via the stage coordinator on 2026-12-11, ratified
the interim machine success framing as final — one payload per
invocation terminated exactly once by the pipeline, native
`String` verbatim under the SPEC-17 terminator rule,
`()`/empty `String`/`ExitCode` silent, JSON-capable custom
payloads emitted once terminated — and decided that #23 owns
handler `Console` diagnostic capture with per-invocation
isolation (suppressed on success, folded into this document on
failure). This addendum records that ratification alongside
this proposal; it changes nothing in the Status above. ADR-28
remains Proposed; its acceptance (explicit maintainer review,
per the change process) is a merge-time act, not effected by
recording the ratification here or by merging #23. Acceptance
was later recorded for issue #86 on 2026-12-12 (see Status
above).
