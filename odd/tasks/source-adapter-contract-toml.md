# Issue #100 — 07.04 source adapter contract, neutral Value, and default TOML adapter

Branch: `AiluraCheetah/feat-07.04-source-adapter-contract-neutral-value`.
Delivery: `ask-on-risk` (default); local work-unit commits on the feature
branch, push/PR only on user request. Forecast: about 900 authored changed lines
(contract, TOML adapter, conformance kit, docs alignment), so the strategy
choice is only applied if publishing is requested. Test runner:
`cargo test -p coconsole-config --locked` first (RED before GREEN), then the
AGENTS.md quality set.

Objective: third-party developers implement a configuration source adapter
against a stable, format-neutral contract, proven by the shipped default TOML
adapter and a conformance test kit (`crates/coconsole-config/tests/`). No
production engine adoption beyond ADR-33 in this substage; the 07.11 engine
integration builds on this contract. Design decisions recorded as made (pre-1.0
scaffold, revisable by review): `Value::Table` wraps a `BTreeMap<String, Value>`
for deterministic iteration; `SourceDocument` root is that same map type so the
root-is-a-table invariant holds by construction; `SourceOrigin` is
`{ label, Option<PathBuf> }` (a developer-chosen source name plus optional file
path, never a value); `ConfigError` is a closed enum (`Io` by `ErrorKind` only,
`Parse` with line/column only, `UnsupportedExtension`, `InvalidDocument` with a
static reason) with a manual `Display` whose single format site is the redaction
guarantee — reason recorded at the type per `references/coding-standard.md` §5,
in place of the plan's thiserror default; the `ConfigSource` trait is
synchronous with a default `check_extension` pre-parse gate driven by
`supported_extensions`; TOML datetimes convert to `Value::String` (their TOML
textual form, per ADR-33 duty 6: no datetime kind); TOML keys/tables map as
written (a quoted `"a.b"` key stays one map segment); only the `toml` dependency
lands now — `serde`/`dirs` land with 07.02/07.14 that need them, per the crate
README boundary. Risk: item 2 (error redaction is a security guard: secret
values must never reach diagnostics) and item 5 (new `toml` dependency at the
locked 1.2.3 line); item 3 does not fire (new API on a scaffold crate with no
existing public items).

## Specs

- S1: "Exact contract types: a format-neutral `SourceDocument` tree over the
  crate's own `Value` enum (`Null`, `Bool`, `Int`, `Float`, `String`, `Array`,
  `Table`), `SourceOrigin` identifying the winning source, `ConfigError`
  redacted by construction, and synchronous `load`."
- S2: "Default TOML file adapter converting `toml::Value` into the neutral tree;
  TOML keys/tables map as written to canonical paths. Retest against the locked
  `toml` 1.2.3 line (experiment 01-11 proved 0.9)."
- S3: "The adapter declares its supported extensions so the loader's pre-parse
  gate can reject an unsupported extension (for example `.env` where TOML is
  expected) before parsing; a path without extension is decided by the adapter's
  parser alone."
- S4: "Conformance test kit under `crates/coconsole-config/tests/` so external
  adapter authors can validate origin, load, and no-secret-bytes-in-errors
  without modifying this crate."
- S5: "The contract types are public, documented, and exercised by the default
  TOML adapter over real files."
- S6: "The conformance kit passes for the TOML adapter and covers: origin
  reporting, layered document shape, error redaction (no secret values in
  diagnostics), and extension handling (none, supported, unsupported)."
- S7: "Locked `toml` is retested; results recorded against the shipped version."
- S8: "Merge, validation, and provenance code paths consume only the neutral
  tree (no file-format types leak into the core contract)."
- S9: "No production engine adoption beyond ADR-33; the 07.11 engine integration
  builds on this contract."
- Constraint: "Persisted format remains TOML only (SPEC-18); errors never carry
  secret values; consumer MSRV 1.91."
- Non-goals (verbatim scope limit): "Shipping YAML/JSON or other format adapters
  (external work against this contract); the store (07.16); engine merge
  semantics (07.11)."

Assumptions (marked): A1 — the conformance kit is reusable check helpers in
`tests/common/mod.rs` plus kit-driven integration tests; an external author
validates by using the same checks from their own crate's tests against their
adapter (integration-test helpers are not importable downstream, and a public
kit API would be speculative surface). A2 — extension comparison is ASCII
case-insensitive and declared extensions may carry a leading dot. A3 — retest
evidence is recorded in the crate README against the shipped locked version and
toolchain, not as a new experiment directory.

## Tasks

- T1 (S1, S5, S8): contract types in `crates/coconsole-config/src/source.rs`
  (`Value`, `SourceOrigin`, `SourceDocument`, `ConfigSource` + extension gate)
  and `src/error.rs` (`ConfigError`), re-exported from `lib.rs`;
  `toml = "1.2.3"` dependency plus the core-style lint restatement
  (`missing_errors_doc` deny) in `Cargo.toml`. RED first: integration tests
  referencing the API fail to compile. Route: inline. Status: done (RED observed
  as unresolved-imports compile failure; GREEN after implementation).
- T2 (S2, S5, S8): default TOML file adapter in `src/adapters/toml.rs` over real
  files (extension gate before read, read errors by kind only, parse errors by
  line/column only, recursive conversion incl. datetime-to-string). Route:
  inline. Status: done.
- T3 (S3, S4, S6): conformance kit — generic checks in `tests/common/mod.rs`,
  kit tests for the TOML adapter in `tests/conformance.rs` (origin reporting,
  layered document shape, error redaction, extension
  none/supported/unsupported), and a fake external in-memory adapter proving
  implementability from public API alone. Route: inline. Status: done (10
  conformance tests green).
- T4 (S7, S9): docs alignment — crate `lib.rs` docs and README status +
  locked-`toml` retest record, crate-boundaries row, Stage 07 traceability row;
  full AGENTS.md quality set. Route: inline. Status: done (this docs commit;
  quality evidence in L3).

## Log

- L1: "implementa <https://github.com/ailuracollective/coconsole/issues/100>" —
  issue verified OPEN, `status:needs-review`, complexity:medium, milestone Stage
  07; branch `AiluraCheetah/feat-07.04-source-adapter-contract-neutral-value` at
  `9f3de73`.
- L2: Classification: large (new public contract surface, new dependency,
  adapter + kit + docs; design choices would not survive compaction from the
  diff alone). Route: inline, one coherent behavior unit. Baseline commit:
  `9f3de73`. CodeGraph index at the worktree root is corrupt (`SQLITE_CORRUPT`);
  exploration continued with bounded reads and searches.
- L3: Implemented and verified on the normalized tree: contract types, TOML
  adapter over real files, conformance kit incl. a fake external adapter, docs
  alignment with the locked-`toml` retest record. Observed green: RED first
  (unresolved-imports compile failure), then
  `cargo test -p coconsole-config --locked` (8 unit + 10 conformance + 1
  doctest); `cargo fmt --all -- --check`;
  `cargo clippy --workspace --all-targets --locked -- -D warnings`;
  `cargo clippy -p coconsole --all-targets --features json --locked -- -D warnings`;
  `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`;
  `cargo check --workspace --locked`;
  `cargo check -p coconsole --no-default-features --locked`;
  `cargo test --workspace --locked` (exit 0, all suites ok);
  `python3 -m unittest discover -s scripts -p "test_*.py"` (25 ok, 1 skipped);
  `python3 scripts/check_architecture.py` (passed);
  `python3 scripts/check_test_organization.py --current-substage 00.08` (exit 0,
  only pre-existing allowlisted findings); `rumdl check` on the three edited
  docs (clean); `git diff --check` clean. `Cargo.lock` diff is only the new
  `coconsole-config -> toml` edge at the already-locked 1.2.3+spec-1.1.0.
  Commits: implementation slice, then this docs slice. Next: independent
  verifier (Risk items 2 and 5) and native review assessment over the committed
  slice; push/PR remain the user's decision.
- L4: Independent verifier (Risk items 2 and 5): every S# met, no blockers,
  MSRV 1.91 check green, downstream-copy of the kit validated against its own
  adapter; its durable probes landed as `tests/verification_100.rs` (commit
  `6b11bb7`). Native review over base `9f3de73..HEAD` (assess: high,
  escalated on item 2; consent granted for this candidate): four lenses
  captured, final state approved, acknowledgement burned the authority
  (`gentle-ai.review-acknowledged/v1`); no correction opened. Advisory
  findings recorded as later work, never blockers: a dotfile named exactly
  `.env` has no `Path::extension()` and is decided by the parser (doc example
  to be reworded in follow-up); the kit scratch-dir name is predictable; the
  Cargo lint restatement can drift from the workspace table; duplicated
  sentinel in `verification_100.rs`; `as_array` returns `&Vec<Value>` instead
  of a slice; parser position on later lines and `into_root`/`as_array`/
  `as_table` success branches lack direct tests. Feature implementation is
  complete locally (commits `f52e6c8`, `466421a`, `6b11bb7`); push/PR remain
  the user's decision under `ask-on-risk`.
- L5: User asked to bring in `main` and reuse the new code where possible.
  `main` had advanced one commit (`fe3db43`, #106: 07.03 `#[derive(Config)]`
  declaration surface plus the new `coconsole-validation` crate). Merged as
  `6436a9e` with semantic resolution of the six overlapping files
  (`Cargo.lock`, config `Cargo.toml`/README/`lib.rs`, crate boundaries, plan
  traceability): both substages now coexist in `coconsole-config` with no
  name collisions (`Config`/`FieldMetadata` vs `ConfigSource`/`Value`), the
  crate keeps main's `[lints] workspace = true` (dropping the 07.04
  restatement), and docs present declaration (07.03) beside the source
  contract (07.04). No direct code reuse was applicable: declaration
  canonical paths are macro-built strings consumed by 07.11+, and validation
  errors are declaration-level, distinct from load-level `ConfigError`.
  Verified after merge: config tests green with and without the `validation`
  feature (12 unit + 10 conformance + 5 probes + doctest), clippy both ways,
  `coconsole-macros` suite green (Config derive fixtures), architecture and
  test-organization guards pass, workspace check pass. Feature files are
  byte-identical to the reviewed tree (`git diff 174a2ff HEAD` over them is
  empty); reassessment over `fe3db43..HEAD` reads high only via the
  `process_boundary` signal on the already-reviewed `tests/common/mod.rs`, so
  no second review lifecycle was started over identical content. Push/PR
  remain the user's decision.
