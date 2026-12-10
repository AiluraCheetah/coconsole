# Repeatable value flags (Stage 03.20, #300)

Branch: `AiluraCheetah/feat-support-repeatable-value-flags-stage-03.20`. Delivery: work-unit
commits on the feature branch; test runner: `cargo test --workspace --locked`. Route: inline
(one coherent behavior; no writer/verifier trigger beyond the Risk line at close).

## Specs

- S1: "Repeated occurrences of a declared repeatable flag bind all values in invocation order, covered by tests."
- S2: "A single occurrence binds a one-element collection, and absent-flag behavior is defined and tested." Decision (see Log): `Vec<T>` absent binds `[]`; `Option<Vec<T>>` absent binds `None`; a declared default binds a one-element collection when absent and is replaced entirely by explicit occurrences.
- S3: "Help output reflects the repeatable cardinality of the flag."
- S4: "Existing single-value, optional, and defaulted flag behavior is preserved (existing suites green)."
- S5: "Documentation is updated where public behavior changes, including the macros README note that currently defers repeatable value flags."
- Scope note from the issue: "Repeated-occurrence binding for `Vec<T>` or the equivalent repeated-occurrence declaration contemplated by substage 03.20."; "Cardinality reflected in command metadata and in help projection."; non-goal: "Boolean negation pairs and switch occurrence counting (Stage 03.21, #226)".

## Tasks

- T1 (S1, S2, S3): RED integration tests in `crates/coconsole/tests/repeatable_value_flags.rs` — inline, done (RED observed: `Vec<String>: FromStr` unsatisfiable via `required_flag`, no `repeatable` field).
- T2 (S1, S3): Core metadata cardinality (`repeatable` on `InputKind::Flag`) and all constructions — inline, done.
- T3 (S1, S4): Parser `Append` projection, multi-value `Invocation`/`FlagInput`, `__internal` repeatable binders — inline, done.
- T4 (S1, S2, S4): Macro detection/binding/metadata for `Vec<T>` and `Option<Vec<T>>` (plain, optional, defaulted) — inline, done.
- T5 (S3, S5): Help verification, specification/README/plan documentation — inline, done.
- T6 (S4): Full verification per AGENTS.md § Development and verification, plus macro fixtures — inline, done (fmt, clippy `-D warnings`, workspace check + tests, `--no-default-features` check, Python scripts, architecture check, macro fixtures, `git diff --check` all green).

## Log

- L1: "<https://github.com/ailuracollective/coconsole/issues/300>"
- L2: Issue #300 read in full. Absent semantics were not pinned by #219/#230; decided and specified here (S2): absent `Vec<T>` is `[]` (Clap `Append` idiom, metadata not required), `Option<Vec<T>>` absent is `None`, defaulted repeatable absent is a one-element collection and explicit occurrences replace the default entirely (mirrors scalar "explicit value wins"). Repeatable switches/counting remain Stage 03.21 non-goals.
- L3: Metadata design: add `repeatable: bool` to `InputKind::Flag` (orthogonal to `FlagMode`/`required`); workspace is unpublished (`0.0.0`, `publish = false`), so updating in-repo constructions is the migration. Risk line at close: item 3 (public metadata contract changes).
- L4: GREEN evidence: `crates/coconsole/tests/repeatable_value_flags.rs` (10 tests: order, short/`=` spellings, single occurrence, absent `[]`/`None`, seeded defaults replaced by explicit occurrences, `Option<Vec<T>>` + default, grouped `#[args]`, invalid typed value, metadata cardinality, help note, repeatable global across levels). Clap `Append` renders no ellipsis in this layout, so help reflects cardinality via a synthesized "May be repeated" note unless declared help or the global note already applies.
- L5: Latent bug found while adding `Option<Vec<T>>` + default: the pre-existing scalar `Option<T>` + `default` binder arm wrapped its value in `Result::Ok(...)`, which does not compile against the generated binder tuple (present at HEAD, untested combination). Fixed with the same one-line shape change in both arms and pinned by `optional_flag_with_default_binds_some_of_the_default` in `optional_default_flags.rs` plus the repeatable equivalent.
- L6: Closeout: Risks — item 3 (public metadata contract `InputKind::Flag.repeatable` added; all in-repo constructions updated, workspace unpublished). Verification (parent-observed): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo check --workspace --locked`, `cargo check -p coconsole --no-default-features --locked`, `cargo test --workspace --locked` (exit 0), `python3 -m unittest discover -s scripts -p "test_*.py"` (10 tests OK), `python3 scripts/check_architecture.py`, `python3 crates/coconsole-macros/tests/run-fixtures.py` (PASS), `git diff --check` — all green, nothing skipped. Next step: human review / PR decision (no push performed). Implementation commit: `1110a52`.
- L7: Independent verifier (Risk item 3): S1-S5 all met, no blockers; baseline/HEAD differential reproduced the RED and preserved single-value rejection; workspace 397 tests green in scratch. One advisory adopted as a correction: a repeatable global without a default now also notes repetition in its global help text (`s3_repeatable_global_help_notes_repetition`). Verifier probes landed as `crates/coconsole/tests/repeatable_value_flags_verifier.rs` (9 tests). Native assess on `9653687..HEAD`: risk `medium`, `review_due: false` (`under_budget`) — not escalated; the metadata change is the change the issue requested and the workspace is unpublished. Scratch removed by parent.
- L8: CI gate `Rust code analysis` failed the PR1 head: `inputs.rs` exceeded thresholds after the 03.20 additions (sloc 899>850, cyclomatic 191>180, maintainability -37.6<-35). Fixed on the PR1 branch by extracting binder generation to `inputs/bind_impl.rs` (same precedent as `collect_impl.rs`; no behavior change), which inflates the PR1 diff by the moved block — the size-exception rationale in the PR1 body was updated accordingly. PR2 was rebased onto the new PR1 head.
