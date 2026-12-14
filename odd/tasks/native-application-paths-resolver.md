# Issue #102 — 07.14 native application paths resolver

Branch: `AiluraCheetah/feat-07.14-native-application-paths-resolver`.
Delivery: `ask-on-risk` (default); local work-unit commits on the feature
branch, push/PR only on user request. Forecast: about 600 authored changed
lines (resolver module, integration tests, dependency edges, docs/evidence),
so the strategy choice is only applied if publishing is requested. Test
runner: `cargo test -p coconsole-config --locked` first (RED before GREEN),
then the AGENTS.md quality set, plus a Rust 1.91 MSRV check of the new
dependency edge.

Objective: one thin resolver in `coconsole-config` computing conventional,
developer-declared, and explicit locations for user/project configuration,
used by the 07.06/07.07 sources that follow. Design decisions recorded as
made (pre-1.0 scaffold, revisable by review): the resolver returns the
resolved path plus how it was resolved (`LocationOrigin::{Convention,
Declared, Explicit}`) — a convention result is a directory (user:
`config_dir()` plus slug; project: current directory), a declared or
explicit result is that exact path made absolute against the captured cwd;
choosing the settings file name inside a conventional directory belongs to
07.06/07.07, which own those sources. Roots are captured at construction
(construct at load time so relative paths resolve against the then-current
cwd); there is no normalization, canonicalization, existence check, or
upward discovery. Test-time injection (`with_roots`) replaces both roots,
including an explicit unavailable config root. The slug is the core
`ApplicationIdentity` name verbatim (developer composition input).
`dirs` is chosen over `directories`: it offers a direct `config_dir()`,
both declare no upstream rust-version, and `dirs` must pass the workspace
MSRV 1.91 gate at adoption (evidence recorded in the crate README).
Risk: item 5 (new `dirs` dependency and the new config -> core edge at the
already-allowed crate boundary); item 3 does not fire (new API on a
scaffold crate with no existing public items, per the 07.04 precedent).

## Specs

- S1: "no upward discovery; with no declared path the convention applies
  (`config_dir()` plus application slug for user settings, current
  directory for project settings)".
- S2: "a developer-declared absolute or cwd-relative path replaces the
  convention" and "relative paths resolving against the current working
  directory" are covered by tests.
- S3: "an explicit load parameter replaces the location" — and replaces
  the declared or conventional location without adding a layer.
- S4: "an unavailable `config_dir()` skips the user layer without error",
  reported as an explicit "no user layer" outcome, not an error.
- S5: "Tests can inject temporary roots without touching the developer's
  real config directory (temp-path fixtures for 07.23)".
- S6: "Evaluate `dirs`/`directories` against the workspace MSRV 1.91 gate
  and record the choice" — "The `dirs`/`directories` decision and MSRV
  check are recorded in the substage evidence."
- S7: "Application slug derives from the existing core
  `ApplicationIdentity`; no new workspace-crate dependencies beyond
  `coconsole-core`."
- Constraint: "consumer MSRV 1.91" (workspace `rust-version`).
- Non-goals (verbatim scope limits): "Upward discovery from the cwd
  (explicitly rejected); the user/project sources themselves (07.06/07.07);
  XDG or platform variables beyond what the chosen crate exposes."

Assumptions (marked): A1 — the resolver reports how each location was
resolved so consumers can tell a conventional directory from an exact
declared/explicit path; the conventional settings file name is not chosen
here. A2 — roots are captured at construction; `new` falls back to `"."`
when the current directory cannot be determined (documented at the
constructor). A3 — relative declared/explicit paths get the captured cwd
prepended verbatim (no `..`/`.` normalization, no canonicalization).
A4 — MSRV evidence is a real `cargo +1.91 check` of the adopted edge plus
the crates.io metadata recorded in the crate README, not a new experiment
directory.

## Tasks

- T1 (S1–S5, S7): resolver in `crates/coconsole-config/src/paths.rs`
  (`PathResolver`, `ResolvedLocation`, `LocationOrigin`), re-exported
  from `lib.rs`; `dirs` and `coconsole-core` dependencies in `Cargo.toml`;
  unit tests in the module plus public-API integration tests in
  `tests/paths.rs` using injected temp roots. RED first: integration tests
  referencing the API fail to compile. Route: inline. Status: done (RED
  observed as unresolved-imports compile failure; GREEN after
  implementation).
- T2 (S6): substage evidence — `dirs`/`directories` decision and MSRV 1.91
  check recorded in the crate README; `lib.rs` docs, crate-boundaries row,
  and Stage 07 traceability row aligned. Route: inline. Status: done.
- T3 (S1–S7): full AGENTS.md quality set on the normalized tree, plus
  `cargo +1.91 check -p coconsole-config --locked` as the MSRV gate.
  Route: inline. Status: done (evidence in L3; independent verifier for
  the Risk item 5 edge follows over the committed slices).

## Log

- L1: "Implementa #102" — issue verified OPEN, `status:needs-review`,
  `complexity:medium`, milestone Stage 07; branch
  `AiluraCheetah/feat-07.14-native-application-paths-resolver` at
  `bb67397` (07.04 merged), clean tree.
- L2: Classification: large (new public resolver surface, two dependency
  edges, integration tests, recorded evaluation evidence; design choices
  would not survive compaction from the diff alone). Route: inline, one
  coherent behavior unit. Baseline commit: `bb67397`. CodeGraph index at
  the worktree root is present and was used for `ApplicationIdentity` and
  the core naming contracts. `dirs` 7.0.0 and `directories` 6.0.0 both
  declare no rust-version (crates.io metadata, 2026-12); `dirs` chosen
  per S6 (direct `config_dir()`, thinner surface) subject to the 1.91
  build gate in T3.
- L3: Implemented and verified on the normalized tree: `PathResolver` (`new`
  over live `dirs` roots, `with_roots` injection including an unavailable config
  root), convention/declared/explicit resolution for both layers with the
  decided no-user-layer `None` outcome, unit tests plus `tests/paths.rs`
  public-API tests over injected temp roots, and the `dirs`/`directories`
  decision record in the crate README. Observed green: RED first
  (unresolved-imports compile failure for
  `PathResolver`/`LocationOrigin`/`coconsole_core`), then
  `cargo test -p coconsole-config --locked` (21 unit + 10 conformance + 9
  paths + 5 verification_100 + 2 doctests);
  `cargo +1.91 check -p coconsole-config --locked`;
  `cargo +1.91 test -p coconsole-config --locked --test paths` (9 passed under
  the MSRV toolchain itself); `cargo fmt --all -- --check`;
  `cargo clippy --workspace --all-targets --locked -- -D warnings`;
  `cargo clippy -p coconsole --all-targets --features json --locked -- -D warnings`;
  `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`;
  `cargo check --workspace --locked`;
  `cargo check -p coconsole --no-default-features --locked`;
  `cargo test --workspace --locked` (exit 0, no failures);
  `python3 -m unittest discover -s scripts -p "test_*.py"` (25 ok, 1 skipped);
  `python3 scripts/check_architecture.py` (passed);
  `python3 scripts/check_test_organization.py --current-substage 00.08` (exit 0,
  only pre-existing allowlisted findings); `rumdl check` on the four edited docs
  (clean); `git diff --check` clean. MSRV evidence for the rejected candidate:
  `directories` 6.0.0 also builds under Rust 1.91 (scratch crate in
  `/tmp/opencode`, removed after the check); `dirs` was adopted per S6. No
  existing behavior changed (new module and re-exports only), so the ODD
  differential check has no touched command to compare; the unchanged
  conformance and verification_100 suites pin the prior surface. `Cargo.lock`
  diff is the new `dirs`/`dirs-sys` packages plus the config -> core edge.
  Commits: implementation slice, then docs slice (this file force-added,
  matching the 07.04 precedent: `odd/` is locally excluded but earlier feature
  documents are tracked). Next: independent verifier (Risk item 5) and native
  review assessment over the committed slices; push/PR remain the user's
  decision.
- L4: Independent verifier (Risk item 5) over baseline `bb67397..5a36448`:
  every S# met, no blockers, RED reproduced at baseline from the HEAD tests
  and GREEN at HEAD, both `dirs` 7.0.0 and `directories` 6.0.0 rechecked on
  the real Rust 1.91.1 toolchain in scratch. Its durable probes landed as
  `tests/paths_probes.rs` (commit `03fda42`, 12 tests, with two environment
  guards added by the writer: the XDG equality assert only for absolute
  values, and the real-root exclusivity assert skipped when the temp dir
  lives under that root). Advisories recorded, never blockers: the slug is
  verbatim, so path-like identity names are unsanitized components (`..`,
  `a/b`, and an absolute name replacing the root via `join`) — exactly the
  recorded design, with validation owed by 07.06/07.07 before opening; an
  empty declared path counts as declared; a relative injected config root
  stays relative. Live unavailability of `config_dir()` is not producible
  on this Linux host (`dirs` falls back to the passwd home), so the `None`
  outcome is verified through injection. Verifier scratch removed by the
  parent. RDD is on (global): native review assessment over the committed
  slices follows. PR opening is blocked on the maintainer applying
  `status:ready` to #102 (currently `status:needs-review`); push/PR remain
  the user's decision.
- L5: Native review over `bb67397..7ccb08e` (assess: high, escalated on
  Risk item 5; consent granted for this candidate): the four lenses
  (risk, resilience, readability, reliability) were captured, the final
  state is approved, and the exact acknowledgement burned the authority
  (lineage `review-8b4638380084a5a9`, `gentle-ai.review-acknowledged/v1`);
  no correction opened. Advisory findings (14, all informational, recorded
  as later work, never blockers): the verbatim slug caveat belongs in the
  public `user_location` contract and slug validation is owed by
  07.06/07.07 before opening (also flagged by the verifier); the `"."`
  cwd fallback in `new` is invisible to callers; an empty declared path
  counts as declared and a relative injected root stays relative, neither
  stated in the constructor contract; Windows drive-relative prefixes are
  not handled by `absolutize`; the live-roots probe re-derives `dirs`
  rules from ambient env and can flake outside Linux norms;
  `ResolvedLocation::into_path` has no consumer yet; the duplicate
  `coconsole-core` dev-declaration adds nothing over the normal edge; the
  in-module tests restate the integration contract; the README paths
  paragraph is dense. Implementation is complete locally (commits
  `d5edbd4`, `5a36448`, `03fda42`, `7ccb08e`, plus this log entry); PR
  opening waits on `status:ready` on #102.
- L6: Post-approval CI failures on the merged-with-main head, diagnosed
  from job logs and fixed: (1) Windows unit tests failed on rooted paths
  (`/elsewhere/...`) because the Kody fix stripped `RootDir` as well as
  the drive prefix; `absolutize` now special-cases only drive-relative
  prefixes and rooted paths keep standard `join` semantics on the
  captured cwd's drive (windows test expectations updated; Linux suites
  and windows-gnu `--all-targets` check green). (2) `cargo deny` rejected
  `option-ext` 0.2.0 (MPL-2.0, transitive via `dirs-sys`):
  `directories` shares the same transitive dependency, so `deny.toml`
  gained a scoped license exception for that one crate (reviewed policy
  change, recorded in the crate README decision record); `cargo deny
  check` (0.22.3, the CI pin) passes locally.
