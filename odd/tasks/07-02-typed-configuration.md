# 07.02 typed configuration structs and unknown-field split — issue #103

Objective: consumer config structs deserialize from the 07.04 neutral
tree under the decided unknown-field policy, with Serde contract tests
pinning both modes. Branch:
`AiluraCheetah/feat-07.02-typed-configuration-structs-and-unkno`.
Delivery: ask-on-risk; test runner: `cargo test` for the touched
crates plus the AGENTS.md quality commands.

## Specs

- S1 (goal, verbatim): "Consumer config structs deserialize from the
  neutral tree under the decided unknown-field policy, with contract
  tests pinning both modes."
- S2 (scope, verbatim): "Typed struct contract over the 07.04 neutral
  tree: required vs defaulted fields, `Option` handling at the type
  level, and the interaction with compiled defaults (07.05)."
- S3 (scope, verbatim): "Unknown-field modes: default ignore at load,
  opt-in strict rejection with a redacted diagnostic naming the field
  path."
- S4 (scope, verbatim): "Serde contract tests as the executable
  specification of the typed surface."
- S5 (acceptance, verbatim): "A struct with required, defaulted, and
  `#[secret]`-classified fields round-trips through the neutral tree
  in contract tests."
- S6 (acceptance, verbatim): "Unknown fields are ignored by default
  and rejected under the opt-in strict mode, each proven by test;
  diagnostics name path and expected shape without values for
  secret-classified fields."
- S7 (acceptance, verbatim): "The store-side preservation half of the
  split is asserted as preserved-document behavior for 07.16/07.17 to
  consume (no silent dropping at load time either)."
- S8 (acceptance, verbatim): "Blocked by #{n03} (07.03 declaration
  surface) — this issue does not redefine attribute syntax."
- S9 (non-goals, verbatim): "Validator semantics (07.12); defaults
  mechanism (07.05); store editing (07.16)."
- S10 (constraints, verbatim): "fields remain plain typed values
  (secret classification is metadata, per 07.03); consumer MSRV 1.91."
- S11 (requirement change, user direction 2026-12-14, superseding
  the original assumption): "Si debemos reulas los que aprobo el
  adr" — reuse what ADR-33 approved instead of the hand-rolled
  bridge: the `config` 0.15.27 engine (ADR pin, `toml` feature
  only) owns typed deserialization behind stamped values (duty 1
  shape), uniform `try_deserialize` retrieval, and rebuilt
  redacted diagnostics that discard engine error text (duties
  3/7). Accepted consequence: rebuilt errors name the retrieval
  root and expected type, not the nested field path. The strict
  mode stays the consumer's opt-in `#[serde(deny_unknown_fields)]`
  declaration, which the engine deserializer honors.

## Tasks

- T1 (S2, S4-S7) RED: contract tests first — config-crate bridge units
  plus downstream facade-shaped contract tests. Route: inline.
  Status: done — both suites failed to compile with unresolved
  `from_document`/`from_value`/`to_value` imports (observed RED).
- T2 (S1-S3, S5, S10) GREEN: serde bridge over the neutral tree,
  redacted kind-only extraction errors with value-error path naming,
  `to_value`/`from_value`/`SourceDocument` extraction. Route: inline.
  Status: done — `crates/coconsole-config/src/typed.rs`; config
  contract suite 9 passed.
- T3 (S4, S7) wiring and docs: Cargo edges (`serde_core` normal for
  config, dev `serde` derive), lib re-exports, crate README and stage
  plan status. Route: inline. Status: done (this commit).
- T4 (S1-S10) verification: focused suites, facade contract suite,
  clippy/fmt/architecture/test-organization gates, independent
  verifier for the secret-redaction risk item. Route: inline +
  verifier. Status: done — verifier found one blocker (enum variant
  named the document value), fixed in one correction batch with its
  two regression probes added as tests, recheck closed it; facade
  contract suite 8 passed; full AGENTS.md quality set observed green
  before the correction, focused suites + clippy re-observed green
  after it.

## Log

- L1 (2026-12-14, verbatim user request): "Implementa #103"
- L2 (2026-12-14): Blocker check — 07.03 (#99/#106) and 07.04
  (#100/#111) are merged on this branch's base, so #103's blocker is
  satisfied. Design decision recorded in S11: strict mode is the
  consumer's `#[serde(deny_unknown_fields)]` declaration; extraction
  errors never interpolate values (kind-only `Unexpected`), so secret
  redaction holds by construction for every field. Next: T1 RED.
- L3 (2026-12-14): RED observed (unresolved bridge imports in both
  suites), then GREEN inline. Independent verifier (Risk item 2:
  secret values in diagnostics) returned S1-S5/S7-S11 met and S6
  blocked: `unknown_variant` interpolated the document-supplied
  variant, leaking a secret-classified enum's value in Display and
  Debug. One correction batch: `unknown_variant` no longer names the
  received variant (expected list only); the verifier's two probes
  became regression tests in both suites. Scoped recheck: blocker
  closed on unit/payload-key/tagged/secret-enum probes; sentinel in
  neither Display nor Debug. Out-of-scope fixture lockfile churn from
  a test run was reverted.
- L4 (2026-12-14): Observed green: `cargo test -p coconsole-config`
  (incl. typed 9), `cargo test -p coconsole --test config_typed`
  (8), `cargo test --workspace --locked` (exit 0), workspace +
  json + all-features clippy `-D warnings`, `cargo fmt --all --
  --check`, `cargo check` workspace and facade no-default-features,
  `make check-md` (rumdl, 129 files), architecture guard, test
  organization (`--current-substage 00.08`), Python unittest suite
  (25 ok, 1 skipped), `git diff --check`. The bridge is one module
  over the 400-line planning heuristic because serde_core requires
  the full serializer/deserializer surface per value kind; advisory
  only, no artificial split. Commits: config bridge slice, then this
  docs/downstream slice. Next: native review assessment per RDD
  switch; push/PR remain user decisions.
- L5 (2026-12-14): User directed bringing in `main` and reusing what
  serves. Merged `origin/main` (`97dc434`, 07.08 environment
  snapshot #112) into this branch: its opt-in `environment` feature,
  `EnvironmentSource` adapter, `ConfigError::NonUtf8Value`, CI and
  Makefile test wiring are reused as-is; the manifest auto-merged
  (`environment` feature beside `serde_core`). Content conflicts in
  `lib.rs`, the crate README, and the stage plan were resolved by
  combining both surfaces (07.02 typed bridge + 07.08 snapshot);
  `EnvironmentSource` documents are ordinary `SourceDocument`s the
  07.02 extraction already consumes. Re-observed green after the
  merge: config suites default and `--all-features` (environment
  suite included), facade contract suite, clippy all-features,
  fmt, rumdl. The frozen native-review candidate predates the merge;
  changed content is re-offered for review, not silently covered.
- L6 (2026-12-14): Requirement change per S11: replace the
  hand-rolled serde serializer/deserializer bridge (T2 reopened)
  with the ADR-33 engine construction — `config` 0.15.27 stamped
  values + `try_deserialize` + duty 3/7 rebuilt diagnostics, and
  `Config::try_from` (the engine's own serializer) for the
  struct-to-tree direction. Tests rewritten first to the engine
  diagnostic shape (root path + expected type name, sentinel in
  neither Display nor Debug); RED observed against the old bridge.
- L7 (2026-12-14): Engine rework committed (`0a5f5dc`, net
  -1179 lines: hand-rolled bridge replaced by stamped
  `config` values + `try_deserialize` + `Config::try_from`).
  Then merged the advanced `origin/main` (`b63147a`, 07.14 paths
  resolver #113): `paths` module, `dirs` dependency, and deny
  exception taken as-is; conflicts in manifest, lockfile, crate
  docs, and plan resolved by combining both surfaces; lockfile
  regenerated from ours plus the #113 additions. Re-observed
  green: config suites `--all-features` (typed, environment,
  paths), facade contract suite, fmt, rumdl, architecture guard.
- L8 (2026-12-14): Independent verifier on the engine rework at
  `d6afce0`: S1-S11 met, no blockers; sentinel absent from Display
  and Debug on all five redaction probes (wrong-type, strict,
  missing-required, unknown variant, u16 overflow); ADR pin and
  no-hand-rolled-bridge confirmed. Its durable redaction probes
  landed as `crates/coconsole/tests/config_typed_redaction.rs`
  (5 tests, green), and the advisory engine numeric-string
  coercion was pinned deliberately in `tests/typed.rs`
  (`engine_numeric_string_coercion_is_pinned_deliberately`).
  MSRV verified: `cargo +1.91 test -p coconsole-config --test
  typed` green. Clippy clean on both crates after the probes.
- L9 (2026-12-14): Native RDD review approved on the
  post-merge candidate (24 paths, base `b9bafd6`): assess
  high (escalated item 2), consent granted by the user, four
  lenses (risk, resilience, readability, reliability) all
  admitted `completed`, final capture approved, exact
  acknowledgement burned the authority
  (`gentle-ai.review-acknowledged/v1`, lineage
  `review-31aed1524637b379`). Advisory findings are
  informational only and stand as later work: slug/path
  boundary semantics in `paths` (owed to 07.06/07.07),
  `deny.toml` wildcard version, `current_dir` dot fallback,
  Windows env-name casing (07.09), unused `into_path`,
  mappings tuple order, and a serialize-side integer-range
  probe suggestion. The earlier wedged lineage
  `review-c0aaab809f42bc0f` remains unacknowledged on its
  superseded pre-merge candidate; delivery follows ordinary
  repository policy.
- L10 (2026-12-14): CodeRabbit review on PR #114 (4 actionable
  findings, 2 Major verified by probe): the engine serializer
  (`Config::try_from`) splits dotted keys into nested paths and
  drops empty containers, so `to_value` broke the neutral-key
  contract and required-field round-trips. Fix per maintainer
  decision: bounded crate-local serializer for `to_value` only
  (literal keys, preserved empties, checked integer narrowing);
  extraction stays on the engine. Minor findings fixed too:
  u64-pair serialize-side overflow probe reaching the narrowing,
  and the nested strict fixture now carries required `port`
  with a positive control. New regression tests:
  `dotted_keys_serialize_literally_in_both_directions`,
  `empty_containers_serialize_and_round_trip`.
- L11 (2026-12-14): Maintainer review of `typed.rs` size
  (710 lines): the bulk is `serde_core` trait surface with no
  defaults (every scalar method and compound associated type is
  required). Trimmed per maintainer approval: `MapKeySerializer`
  now accepts string keys only (numeric/bool/char keys rejected,
  pinned by `non_string_map_keys_are_rejected`) and all
  unsupported-method stubs are generated by one macro. Remaining
  size is trait-mandated boilerplate plus the enum/container
  handling the contract tests pin.
