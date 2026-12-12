# ADR-30: Test global-state isolation inventory

## Status

Proposed. Under consideration through the
[change process](change-process.md); recording this proposal is not
its acceptance. Layer A2 standardization (locks, reset, temp roots)
does not start before this record is Accepted, per the
[test-standardization design](../designs/standardizing-tests-and-stage-08-testing-tools.md)
(Unit 6).

Provenance: the design reserved ADR-28 for this inventory, but ADR-28
was taken by the structured machine-error proposal (2026-12-11,
numbered after ADR-15 proved taken). This record takes ADR-30, the
next unused identifier, and supersedes nothing. The register's
reservation note is corrected in the same change.

## Context

Internal tests touch process-global and shared state whose safe
handling shapes both the per-crate support modules (Layer A) and the
consumer harness API (Stage 08). The inventory below is the evidence
base the design requires before any lock/reset pattern is
standardized: per class, one strategy — inject, serialize, or
subprocess — plus the observable evidence that it currently holds.
Measured by repository grep at recording time (2026-12).

## Inventory

| Class | Current state (evidence) | Strategy | Evidence it holds |
| --- | --- | --- | --- |
| Environment variables | Zero `set_var`/`remove_var` in `crates/**` tests; probes only read inherited env | Inject (future 07.08 environment service, 08.10/08.11 fixtures read-only until then) | Grep count 0; any future mutation must amend this record first |
| Working directory | Zero `set_current_dir` in tests | Inject (temporary paths, 08.12) | Grep count 0 |
| Process stdout/stderr | No process-stream capture anywhere; output goes through injected `SharedBuffer` writers (test-support, facade `tests/common` buffers); subprocess probes pipe child stdio | Inject; subprocess only for real signal/process cases | Stream-injection suites pass without capture; signal/platform probes assert on child pipes |
| Signals | Production handler installs once and never uninstalls (`input/signals.rs` statics); unit tests serialize on the support-home `TEST_LOCK` and reset bridge state; integration tests kill child probe processes | Serialize (unit) + subprocess (integration) | `signal_cancellation` and signals unit suites pass deterministically |
| Static singletons in production | No process-global registry; each test builds/frees its own `FrozenServices` via support helpers (`registry_with`, per-file registries) | Inject (fresh registry per test) | Constructor counters in lifecycle suites prove isolation |
| Test-support statics | Call log, gate, and bounded-wait helpers in `coconsole-test-support`; per-binary locks in crates' `tests/common` (`lock_tests`, `SERIAL`) | Serialize per binary; shared helpers stay in the ADR-22 leaf | Organization checker TO-LCK-01/TO-CNT-01/TO-HLP-01 pass with only the seeded exceptions |
| Time and randomness | No wall-clock assertions; property tests shrink deterministically with persisted regression seeds | None needed today | `graph_properties` seeds file in-tree |

Runner assumption: one process per test binary (both `cargo test`
and cargo-nextest isolate per binary); threads inside a binary run
in parallel, so per-binary locks serialize only within their binary.
A test touching process-global state must either follow its class
strategy above or amend this record first.

## Decision (proposed)

Adopt the per-class strategies above. Layer A2 helpers (lock scope,
reset semantics, temporary roots) may be standardized only as the
table allows, each carrying its removal criterion: the transitional
serial locks and reset helpers are deleted when Layer B container
isolation (08.03/08.05) supersedes the constructor-seam statics that
forced them, not kept alongside.

## Consequences

- New tests that mutate environment, working directory, or process
  streams are blocked on amending this record (and, for capture,
  the deferred serialized half of 08.07).
- The organization checker enforces the support-home side of this
  record mechanically; the strategy side remains review-enforced
  until Layer B lands its isolation mechanisms.
