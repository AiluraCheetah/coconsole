# Coconsole coding standard

Canonical implementation standard for the Coconsole workspace.
Audited at HEAD `21987b9` (historical reference `7cd22c0`, PR #58);
the fixes recorded in §10 landed on top. Where this document and the
vendored Rust handbook (`.agents/skills/rust-best-practices/`)
disagree, this document wins for local code — in particular the
`unwrap`/`expect` policy in §5 (the handbook's quick reference states a
blanket ban that its own Chapter 4 narrows). Upstream chapters remain
vendored verbatim.

Principle: idiomatic Rust that reads plainly. Equivalent engineering
problems get equivalent solutions; merely different code that is
clearer locally stays. Consistency never justifies a rewrite of
correct code.

## 1. Functions and control flow

Preferred: early returns and `let … else` for the expected path,
`match` when distinguishing inner variants, `?` for propagation.
Extract a helper only when its name adds meaning or the knowledge it
encodes is shared (rule of three: two coincidental look-alikes stay
inline; see handbook §1.8). No line-count limits: the async singleton
state machine (`singleton_slot/resolve_async.rs`, ~185 lines) stays
whole because its phases are one state machine, and its module doc
says why.

```rust
// From crates/coconsole/src/dispatch/lifecycle.rs: the shared
// decision is a named helper; each dispatch path keeps its own
// mechanism around it.
pub(super) fn check_not_cancelled(cancellation: &CancellationToken)
    -> Result<(), CommandError>
```

When not: no combinator chains that need commentary to parse, no
one-caller helpers that merely relocate lines, no flag parameters to
force two call sites into one helper (an enum if a mode is real).

## 2. Data modeling

- Repeated multi-field tuples that cross functions get a name:
  a type alias when the tuple itself is the contract
  (`ExecOutcome` in `execution/fold.rs`, `DispatchOutcome` in
  `dispatch/mod.rs`), a small struct when fields evolve independently
  or valid combinations are a subset of representable ones.
- Parallel index-aligned collections are a smell: carry the data on
  the element instead. `Dep` gained `arg_name` rather than travelling
  beside a `Vec<Dep>`/`Vec<Ident>` pair, and `dep_types` disappeared
  entirely because it duplicated `Dep.full_ty`. Alignment by
  construction beats alignment by convention.
- Single-use internal tuples stay tuples (the 4-token generation
  bundle returned by `select_invocation` is produced and consumed in
  one place).
- Newtypes for domain primitives with invariants (`CommandName`
  token wrapper); type-state only when it deletes runtime checks
  cheaply — `Services::freeze(self) -> FrozenServices` deletes the
  "register after freeze" state by consuming the builder, which is
  the model to copy. No builder/type-state machinery for its own sake.

## 3. Ownership and borrowing

Borrowed parameters by default (`&str`, `&[T]`, `&T`); owned when the
API stores or transfers (`String` in descriptors, `Vec` at collection
boundaries). `Copy` only for small plain-data types (≤ ~24 bytes, no
heap ownership: `CommandName`, `HookKind`, ids). `Arc` only for
justified shared ownership across threads/tasks (registry, tokens,
singleton instances); `Rc` never in this workspace's sync primitives.
Interior mutability is confined and documented (`OnceLock` caches,
the cancellation and singleton `Mutex` states, each with its lock
policy at the lock site). Cloning at an API boundary to satisfy an
owned signature is fine; cloning inside loops or to silence the
borrow checker is a design smell to fix in the signature instead.
Do not contort lifetimes to save an inexpensive copy.

## 4. Collections and determinism

Order is a contract wherever diagnostics or resolution depend on it:
registration/declaration order in `Vec`s, `BTreeMap`/`BTreeSet` where
iteration order reaches user-visible output (graph indexes, cycle
paths). `HashMap`/`HashSet` only where order is unobservable
(waiter registries, membership sets) or the container is unordered by
definition. Iterate by reference unless ownership moves; collect
once, at the boundary that needs a collection. No sorting without a
documented determinism reason.

## 5. Error handling

One policy, resolving the handbook tension:

- **Recoverable failures are typed `Result`s.** Library errors are
  typed enums/structs derived with `thiserror`
  (`#[error("…")]`, `#[source]`, `#[from]` only where a `From` impl
  already existed). `anyhow` never enters library code.
- **`unwrap()` is banned in production code.** Enforced by the
  architecture fitness scan over production heads (test modules and
  doc examples exempt). Tests may unwrap.
- **`expect()` is allowed only for genuinely established
  invariants**, with a meaningful message naming the invariant:
  "a visiting node is on the DFS stack"
  (`registry/graph/validation.rs`), descriptor-checked singleton
  cache slots (`singleton_slot/resolve.rs`). Review rejects expects
  whose invariant is not established in nearby code.
- **`unwrap_or`/`unwrap_or_default` only for semantic defaults**,
  never to conceal an invariant violation: `0` meaning "unvisited"
  in the cycle DFS color map is a default with a defined meaning;
  a position lookup that must succeed uses `expect` (above).
- **Assertions** state invariants the type system cannot; they are
  not input validation. Input validation returns typed errors.
- **Mutex poisoning is per-site policy, deliberately not unified**:
  recover the guard where the protected state is plain data that
  stays consistent after a panicking holder (cancellation state,
  singleton slot state, condvar waits — each documented at its lock
  helper), because wedging every waiter is worse than recovering a
  consistent snapshot. Sites protecting cross-field invariants
  must not recover blindly.
- **User-code panics are documented exceptions**: `CommandOutput`
  rendering panics via `expect` on a user `Serialize` impl failure,
  documented at the site. Library code never panics on user input
  without that documentation.

Manual `Display`/`Error` implementations that stay manual, each with
its reason recorded at the type: `DependencyGraphError` (path
joining), `ConstructorFailure` (trait-object wrapper with custom
`Debug`), `ErasedConstructorError` (derived `#[source]` on
`Option<Arc<dyn Error>>` breaks the downcastable-source contract),
`RegistrationError` (conditional display for one variant), `Secret`
(redacted `Debug`/`Display` plus a marker source other code
downcasts to recognize).

## 6. Concurrency and async

Sync and async paths share policies (phase ordering, cancellation
gates, hook semantics — `dispatch/lifecycle.rs` helpers), never
mechanisms: the sync dispatcher owns no executor and rejects async
before-hooks by name; the async dispatcher awaits them. Async state
machines keep their intrinsic structure; simplification that removes
a real interleaving is a defect, not a refactor. Wakers are
registered under the same lock that checks the predicate (the
cancellation token's register-or-miss pattern in
`lifecycle/cancellation.rs` is the reference implementation). RAII
guards own attempt/lease cleanup on every exit including unwinding.
`#[expect(clippy::too_many_lines)]` with a reason is the sanctioned
way to keep a justified state machine whole; silent `#[allow]` is
not (see §9).

## 7. Procedural macros

Analysis and generation stay separate: classification in `deps`/
`params` produces the `Dep` intermediate representation; `resolve`
and `invoker` only render tokens from it. Diagnostics are
`syn::Error` at the user's span (`Span` from the parsed tokens, never
`Span::call_site()` for user-facing errors). Shared generation lives
in `crate::dependency`; service-specific error channels stay in
`service/resolve.rs`. Generated token shape is a compatibility
surface: changing it requires the fixture suite (trybuild snapshots
plus the Python specials) to pass unchanged in case coverage.

## 8. Modules and visibility

One responsibility per file; `mod.rs` roots name the topic, not a
grab-bag. Visibility is the narrowest that works
(`pub(super)` < `pub(crate)` < `pub`), widened only for generated
code in downstream crates. No `utils`/`common`/`shared` modules —
shared knowledge gets the domain name of its owner (the dependency
generation example above). Cross-module structure follows the
runtime flow: application → parser → dispatch → execution.

## 9. Documentation and comments

- `//!` states what a module is for and the invariants it owns.
- `///` states the public contract: purpose, errors (`# Errors`
  when returning `Result` — enforced in `coconsole-core` today,
  advisory elsewhere), panics where `expect` is used, and examples
  that compile.
- `//` explains why: invariants, ordering decisions, workarounds,
  ADR links. It never restates the next line. A comment that
  describes what code does in steps is a sign the function wants a
  name (handbook §1.6/§8.5), not a longer comment.
- Stale or duplicated doc text is a defect: `output/pipeline.rs`
  carried two stacked paragraphs describing one function; the merge
  in this change is the expected shape.
- `TODO` only as `TODO(#issue): …` with a live issue. Historical
  narrative belongs in ADRs, not code comments.

## 10. Testing

Tests are living documentation: descriptive names
(`<unit>_should_<behavior>_when_<state>` or module grouping), one
behavior per test, action and assertion inline (DAMP over DRY for
assertions; helpers only for setup/fixtures). Small finite domains
are tested exhaustively instead of sampled (exit-code ranges over
all `u16`). Property tests encode by-construction oracles
(acyclic-by-construction graphs), never "does not panic" alone.
Compile-pass/fail contracts live in trybuild fixtures with blessed
diagnostics; expectations are never edited to make a change pass
without a spec decision.

## 11. Performance

Measure before optimizing (the `resolution_cost` example is the
registered baseline for resolution). Avoid allocation on hot paths
(session resolution, dispatch) and prefer startup-time allocation
where it buys simplicity (frozen registries, graph indexes).
Iterator chains when transforming; explicit loops when exiting
early or performing side effects. No `unsafe` (workspace lint
denies it; the one Windows VT site is isolated and documented).

## 12. Enforcement classification

### Automatically enforced

- rustfmt (pinned toolchain), Clippy `-D warnings` (workspace lint
  levels in root `Cargo.toml`), `unsafe_code`/`unused_must_use` deny.
- Production `unwrap()` ban (architecture fitness scan).
- Crate/module boundaries (architecture checker + cargo-strata).
- No QA crates in normal/build deps (checker metadata scan).
- `missing_errors_doc` in `coconsole-core` (deny); advisory
  elsewhere — enabling it workspace-wide measured ~80 sites, so it
  ratchets per crate as docs are touched, starting with core.
- Code-metrics ratchet (per-file thresholds in CI, calibrated
  2026-12-08): retained as-is. The tool reports per-file aggregates;
  per-function drill-down is a review trigger (a file approaching
  its threshold or a function mixing responsibilities), not a new
  automated gate — no baseline exists for function-level thresholds
  and inventing one now would be arbitrary.

**Review enforced**: `expect()` invariants and messages, poison
recovery choices, helper extraction judgment, ownership/lifetime
design, doc accuracy, abstraction quality.

**Advisory**: iterator-vs-loop preference, collection choice where
order is unobservable, performance trade-offs without measurements,
per-function complexity beyond the ratchet.

Lint suppressions use `#[expect(..., reason = "…")]` (handbook §2.4);
bare `#[allow(clippy::…)]` needs the same justification in the
adjacent comment. The one standing exception is
`non_canonical_clone_impl` in `invocation/typed.rs`, a
`macro_rules!` definition site where `expect` cannot attribute per
expansion; its reason is documented at the macro.

## 13. Exceptions register (audit outcome)

| Site | Pattern | Disposition |
| --- | --- | --- |
| `execution/fold.rs` tuple duplication | sync `execute_full` spelled the alias inline | Fixed: alias reused |
| `dispatch/{sync,async}.rs` return tuples | duplicated 2-tuple | Fixed: `DispatchOutcome` alias |
| `output/pipeline.rs` docs + `_text_` name accepting machine rendering | duplicated/stale docs, misleading name | Fixed: merged doc, renamed `run_pipeline_with_rendering` |
| `service/params.rs` index-aligned vectors | convention-enforced alignment, redundant `dep_types` | Fixed: `Dep` carries `arg_name`; types derived from `full_ty` |
| `registry/graph/validation.rs` `unwrap_or(0)` | color default intentional; stack position was a concealed invariant | Fixed: `expect` with invariant message; color default kept and documented |
| `singleton_slot/resolve.rs` condvar poison recovery | undocumented local policy | Fixed: comment citing the module lock policy |
| `singleton_slot/resolve_async.rs` `#[allow(too_many_lines)]` | unjustified suppression | Fixed: `#[expect(..., reason)]` |
| `#[allow(too_many_arguments)]` ×5 (tree, nested, dependency, invoker ×2) | unjustified suppressions | Fixed: `#[expect(..., reason)]` |
| `test-support` 11 `unwrap()` on mutexes | bare unwraps in test infra | Fixed: `expect` with per-lock messages |
| `core/lifecycle/cancellation.rs` poison recovery | centralized, documented | Kept — the reference pattern |
| `output/command_output.rs` expect on user `Serialize` | documented user-code panic | Kept — documented exception (§5) |
| Production `unwrap()` count | zero before this change | Now checker-enforced |
| `rust-code-analysis.toml` thresholds | per-file aggregates only | Kept (ratchet); per-function is review-triggered (§12) |

## 14. Audit-trail note

Initial audit reference: `7cd22c0` (PR #58 head at task issue).
Findings were verified at `21987b9` and fixed on top; line references
in §13 describe the pre-fix state. No public API, generated-code ABI,
or behavior changed in the fixes: the macro token streams are
identical (fixtures pass), and the facade changes are internal
names/types only.
