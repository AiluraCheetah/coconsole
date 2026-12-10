# Generated lifecycle hook adapters — issue #205 (Stage 05.09)

Objective: generate erased adapters for annotated `#[before]`/`#[after]`/`#[finally]` hooks so each descriptor accepted by the lifecycle registry carries an invocable callable preserving sync/async mode and metadata. Branch: `SiddharthaGF/fix-issue-205`. Delivery: ask-on-risk; test runner: `cargo test` + macro fixture harness (`crates/coconsole-macros/tests/run-fixtures.py`).

## Specs

- S1: "Each supported before, after and finally annotation generates an adapter and descriptor accepted by the lifecycle registry."
- S2: "Unsupported visibility, signatures and return types produce actionable compile-time diagnostics."
- S3: "Generated adapters preserve the declared sync or async behavior and registration metadata."
- S4: "Compile-fail and runtime tests cover accepted and rejected annotation forms."
- S5: "Documentation explains the supported annotations and their constraints."
- S6 (constraint): "Keep hook declaration annotation-driven; do not require manual adapter registration."
- S7 (user decision, 2026-12-09): erased hook adapters receive only `Option<&FrozenServices>`; owned parameters are resolved by identity like command injection (`inputs.rs` precedent). `ExecutionContext` is not injectable in #205; #206–#208 decide how context reaches hooks. Dispatch order/pairing/error precedence stay in #206–#208. `__typed()` remains the typed surface; visibility is inherited from the annotated fn (Stage 03 precedent).

## Tasks

- T1 [S1,S3,S6,S7] Facade contract: extend `HookDescriptor`/`generated_hook` with sync/async adapter slots mirroring `CommandDescriptor`; `HookEntry` stores adapters; `Hooks::register` copies them (route: inline; commit: this unit)
- T2 [S1,S2,S3,S7] Macro generation: retain param names in `hook.rs` analyze (or reuse `signature::analyze`); generate `__invoke_sync`/`__invoke_async` resolving owned params from `FrozenServices`; install `Some(...)` by mode; sync-hook async-dep precheck (route: inline; commit: this unit)
- T3 [S2,S4] Tests: pass fixture for adapters + runtime invocation through `HookSet` in `lifecycle_hooks.rs`; compile-fail additions only for newly rejected forms (route: inline; commit: this unit)
- T4 [S5,S7] Docs: decide the adapter-inputs contract in `docs/specifications/runtime-and-io.md` (replace `[⚠️ UNVERIFIED]`), macro rustdoc in `crates/coconsole-macros/src/lib.rs`, `hooks.rs` module/register docs (route: inline; commit: this unit)
- T5 [S1–S5] Verification: full AGENTS.md quality gates + differential check on existing descriptor fixtures (route: inline; commit: this unit)

## Log

- L1 (2026-12-09): "<https://github.com/ailuracollective/coconsole/issues/205>" — user supplied the issue URL; branch `SiddharthaGF/fix-issue-205` prepared; issue carries `status:ready` (gate in `.github/workflows/policy.yml`), blocker #204 closed via PR #260.
- L2 (2026-12-09): user decision on adapter inputs: "Solo servicios (recomendado)" — erased adapters receive only `Option<&FrozenServices>`; ExecutionContext not injectable in #205 (see S7). Defaults accepted: `__typed()` stays; inherited visibility; no dispatch in #205.
- Evidence: mapping by read-only explorer (plan 05.09, ADR-15, SPEC-15, #260 descriptors, `command.rs`/`inputs.rs` precedent, fixture harness). Gap: `Hooks::register` currently discards the callable (`crates/coconsole/src/hooks.rs:116-123`); macro generates typed invoker but installs nothing erased (`crates/coconsole-macros/src/hook.rs:97-121`).
- Next: T1+T2 RED first (adapter fixture + runtime test through HookSet), then implement.
- L3 (2026-12-09) Implemented inline (no Writer trigger: one cohesive unit, no parallel disjoint units): `HookDescriptor`/`HookEntry` carry `SyncHookAdapter`/`AsyncHookAdapter` slots (exactly one by mode); macro generates `__invoke_sync`/`__invoke_async` reusing `service::dependency_kind`, `inputs::dependency_base` (now `pub(crate)`), `shared_assertion`, sync precheck via `validate_sync_handler`; `HookEntry` `Eq`/`PartialEq` derives dropped (fn-pointer identity is meaningless; nothing in-tree compared entries). RED observed: `cargo test -p coconsole --test lifecycle_hooks` failed `E0599` (no `sync_adapter`) before implementation; GREEN after.
- Verification (observed): `cargo test -p coconsole --test lifecycle_hooks` 4 passed (incl. new `generated_adapters_are_stored_and_invoke_with_frozen_services`); `python3 crates/coconsole-macros/tests/run-fixtures.py` PASS (new `hook-adapters` case + all pre-existing cases incl. `invalid-hooks` exact diagnostics — differential evidence that touched macro paths kept prior behavior); `cargo clippy --workspace --all-targets --locked -- -D warnings` OK; `cargo check --workspace --locked` OK; `cargo check -p coconsole --no-default-features --locked` OK; `cargo test --workspace --locked` all suites ok (53 result lines, 0 failed); `python3 -m unittest discover -s scripts` OK (10 tests); `python3 scripts/check_architecture.py` passed; `cargo fmt --all -- --check` OK; `git diff --check` OK.
- Risk: item 3 (contracts others consume) — `HookEntry` loses `Eq`/`PartialEq`; doc-hidden `generated_hook` ABI gains adapter params (macro is the only caller; pre-release 0.0.0 scaffold). Not item 1/2/4/5; item 6 does not apply (workspace tests + fixtures pin behavior).
- Next: commit work unit on `SiddharthaGF/fix-issue-205`; native review assess; push/PR only on user decision.
- L4 (2026-12-09) Independent verification (escalated item 3): all S1–S7 met, no blockers; RED reproduced at baseline `677349f` (`E0599`), GREEN at candidate. Verifier probes adopted as regression tests in `crates/coconsole/tests/lifecycle_hook_adapters.rs` (all kind×mode slots through the registry, name/type identity, optional resolution, sync-async precheck messages, async dep await, ExecutionContext-not-injected, `Arc<dyn Trait>` binding sync/async/optional). Advisory closed: non-std `Arc` spelling rejection now pinned in `invalid-hooks.rs` + `run-fixtures.py` (span `Arc`, line appended at fixture end). Fixture harness PASS again after adoption; verifier scratch removed by parent.
