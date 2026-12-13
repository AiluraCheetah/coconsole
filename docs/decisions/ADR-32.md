# ADR-32: Output failure handling per stream and platform

## Status

Proposed. Decisions D36/D37 were recorded in the Stage 06 design
(`docs/designs/stage-06-console-results-and-errors.md`); this record
registers the implemented contract under the same proposal discipline
as ADR-28. Acceptance is the maintainer's merge-time act on PR #56;
the normative text in SPEC-17 governs only once this record is
Accepted and the SPEC is revised in that change, per the precedence
rules in the specification README.

## Context

Framework pipeline writes could fail (broken pipe, partial write,
flush failure) while the process boundary collapsed every such
failure to status 1, retried the diagnostic write on the very stderr
lock that had just failed, and left the failure classes
indistinguishable from a general command failure. Issue #27
(06.17) required a decided stream × platform × failure-class
status/diagnostic matrix, with unrepresentable `CommandError`
codes remaining construction failures under 06.14 (ADR-17 family,
SPEC-17 exit-code paragraph) and never entering the matrix.
Affected contracts: SPEC-17 (results and status), SPEC-16 (stream
roles), and the doc-hidden `__internal::render_text` generated-code
ABI.

## Decision

Classify every framework pipeline write/flush failure at the single
rendering stage and map it to a status (D36/D37):

| Stream | Failure class | Status | Diagnostic |
| --- | --- | --- | --- |
| stdout | immediate `BrokenPipe` (write or flush) | 141 | class diagnostic |
| stdout | partial write, any kind | 1 | partial-write diagnostic naming the accepted count |
| stdout | other write/flush failure | 1 | write or flush diagnostic |
| stderr | any class | already-decided status stands | none; no further write attempted |

- The intended status (primary `CommandError` code, else first
  secondary, else binary outcome status) is decided before any
  write. A stdout failure supersedes success/secondary status
  because the payload was not delivered; a primary failure writes
  no stdout. Diagnostics are one text line in text rendering, or
  the same text folded as an `error` diagnostic into the versioned
  machine document in machine rendering.
- `Interrupted` writes/flushes retry in place on stdout only; on
  stderr an `Interrupted` error is a stderr failure (stop, status
  stands, no retry).
- Detection is by `io::ErrorKind::BrokenPipe`; 141 is
  representable on every platform (on Windows it is the reserved
  code under D26). Output failures are not `CommandError`s: their
  status is fixed by this matrix, never by document exit codes.
- `__internal::render_text` returns the mapped `ExitCode` directly
  instead of `io::Result<ExitCode>`: output failures are mapped
  statuses reported on stderr where it accepts writes, not
  propagated errors. Consumer `Console` writes keep propagating
  `io::Error` to the handler unchanged (06.03).

## Rationale

141 for an immediate stdout broken pipe follows the shell SIGPIPE
convention so pipelines can distinguish "consumer closed the pipe"
from a command failure; a partial write already delivered bytes
that cannot be retracted (experiment 01-09 evidence) and stays a
failure (1) with its accepted count named. No-retry on stderr
failure avoids recursion on a broken diagnostic stream while the
already-decided status remains truthful. Keying detection on
`ErrorKind` makes the matrix platform-independent by construction.

## Alternatives

- Quiet success on broken pipe, or failure 1 for every output
  failure regardless of class (rejected in D36): loses the
  downstream-closed distinction callers rely on.
- Retry the diagnostic on stderr failure (the pre-change boundary
  behavior): recursion on a broken stream, rejected by D37.
- Fold output failures into the machine document as a synthetic
  `CommandError` (including a custom 141): 141 is unrepresentable
  as a custom code on every platform (06.14), so the document would
  misreport the process status; rejected. The folded-field design
  keeps the document's codes exclusively `CommandError` codes.
- Keep `render_text` propagating `io::Error`: leaves the mapping
  to every generated-code caller instead of the single pipeline;
  rejected for the same reason the pipeline is single.

## Consequences

- Breaking for `__internal` consumers of `render_text` (doc-hidden
  ABI, updated in-tree and in fixtures in the same change).
- Observable behavior change: stdout output failures can now exit
  141 or carry class diagnostics; stderr failures stop secondary
  reporting. Both are pinned by the `text_output` integration rows
  and the `output` unit/probe suites.
- No new dependencies; `thiserror` (already a facade dependency)
  derives the internal `OutputFailure` error.
- Follow-up: Windows real-pipe evidence remains recorded as
  unavailable per D41, not claimed. macOS evidence is recorded in
  [experiments/06-17-macos-output-failure](../../experiments/06-17-macos-output-failure/README.md)
  (#88): since #52 re-enabled the macOS CI leg, the matrix rows —
  including the real closed-pipe row — are observed on a hosted
  macOS runner, with real-pipe partial/other/stderr classes and
  the `--features json` machine target named there as uncovered
  on macOS, not claimed. No local manual macOS run is claimed.

## References

- Issue #27 (06.17); SPEC-17 output-failure paragraph; SPEC-16
  stream roles.
- Design decisions D36/D37/D41/D26 in
  `docs/designs/stage-06-console-results-and-errors.md`; plan
  substage 06.17 in `plan/06-console-results-and-errors.md`.
- Experiment 01-09 (`experiments/01-09-output`) for partial-write
  and failed-stderr semantics.

## Evidence

- `cargo test -p coconsole --features json --test text_output`:
  construction rows and per-class matrix rows at the public seam,
  including a real closed Unix pipe mapping to 141.
- `cargo test -p coconsole --lib` (`output` unit tests and
  scripted probes): folding, supersession, interrupted retries,
  and no-retry attempt counts.
- Independent verification over the feature document (S1–S6 met
  on Linux, baseline `34e8a0c`) and the native RDD review approval
  recorded in `odd/tasks/output-failure-handling.md` (L4).
- Windows real-pipe behavior remains pending, recorded as such
  (Unix-gated real-pipe test; synthetic `ErrorKind` rows run on
  Windows CI). macOS: hosted-CI observation recorded in
  [experiments/06-17-macos-output-failure](../../experiments/06-17-macos-output-failure/README.md)
  (#88, D41) — per-class results and the classes still uncovered
  on macOS are named there; no local manual macOS run is claimed.
