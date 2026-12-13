# Runtime, hooks and terminal I/O

Source: [ADR-13–ADR-17](../../references/decisions.md#execution-and-io)
and [ADR-23](../../references/decisions.md#agents-packaging-and-quality).
See the [traceability index](README.md#adr-coverage) and
[POC-03](open-evidence.md#poc-03) through [POC-05](open-evidence.md#poc-05).

## SPEC-13

**Execution modes.** Preserve separate synchronous and asynchronous execution
paths. Reject async dependencies of sync handlers, including transitive
dependencies, rather than inserting a hidden `block_on`. A sync-only app MUST
be able to run without Tokio. For the optional Tokio async integration, default
to `current_thread`; multithreaded use requires declarative opt-in. An async
handler may use both sync and async dependencies. Integration with an already
running runtime is deferred. Help, version and machine introspection MUST NOT
initialize business services or start an unnecessary runtime.

The minimal synchronous slice selects the generated adapter from a validated
standalone descriptor or the explicitly registered command tree. Parsing and
typed input validation run before the selected handler. A help or version
request returns display text without selecting a handler. Synchronous
declarations with injected parameters resolve from the application's frozen
registry after input binding and before the handler runs (see handler
injection in the dependency specification); asynchronous handlers and
asynchronous services are rejected by this slice without being polled or
blocking. Native rendering and process status are integrated with the
executable facade: rendering/status precedence was decided in #209 and
integrated in #215, where rendering commits only after dispatch
completes — finally hooks included (see the SPEC-15 precedence and
integrated-lifecycle paragraphs below, and SPEC-17).
Verify with `cargo test -p coconsole --test sync_execution --locked`.

The asynchronous path is caller-polled: `run_async` on either application
returns the execution future without polling it, and the consumer's own
executor drives it — the framework owns no runtime, inserts no hidden
`block_on`, and needs no Tokio dependency. An asynchronous leaf polls
through its generated adapter and resolves synchronous and asynchronous
dependencies (transient, singleton, optional, and trait-bound): async
singleton waits park on wakers instead of blocking the executor, while
synchronous constructors and leaves run inline on the polling thread and
may block it. The framework's guarantee is runtime management only — no
started runtime, no hidden `block_on`. Async
singleton waiters park on wakers, and dropping the execution future
cancels cooperatively, releasing any in-progress singleton lease. Async
handler futures must be `Send`, so trait-object dependencies used across
await points need `Send + Sync` bounds. The synchronous path remains the
runtime-free default and rejects async-only work instead of blocking or
switching modes.
Verify with `cargo test -p coconsole --test async_execution --locked` and
`cargo test -p coconsole-container --test async_resolution --locked`.

The opt-in Tokio integration is the `tokio` feature of the `coconsole` facade;
it depends on Tokio only when enabled, so a synchronous build resolves no Tokio
dependency and the synchronous `run` contract is unchanged. With the feature,
`run_tokio` on either application type owns a runtime for the call: it parses
first (help and version return display text without starting a runtime), builds
the runtime of the flavor declared before running — `current_thread` by default,
or `multi_thread` when the application opted in with `.tokio_multithread()`
under the `tokio-multithread` feature (`tokio` plus Tokio's `rt-multi-thread`;
the declared choice fails rather than silently downgrading when that feature is
off) — drives the asynchronous path with `block_on`, and drops the runtime
before returning its status. The opt-in may be declared on the application draft
before composition, or set afterwards through the `tokio_multithread(&mut self)`
setter both composed application types expose symmetrically (#308: symmetrize
the setters and amend this sentence, over removing the post-composition setter
and keeping the draft-only shape). A composed setter needs `&mut` access while
the entry points consume the application or borrow it for an in-flight
invocation, so the flavor cannot change while an invocation is running; between
repeated in-process invocations the holder of `&mut` may change it for later
calls. Multithread is never the default flavor. Runtime creation is therefore
framework-owned exactly for that call. Calling `run_tokio` from a thread with a
Tokio runtime already current fails as a general failure without creating a
nested runtime and without polling the handler: Coconsole never silently creates
nested runtimes or `block_on`s from inside one. An application invoked from an
existing runtime reuses that runtime instead by polling `run_async` on it, which
remains the caller-polled path above. Verify with
`cargo test -p coconsole --features tokio --test tokio_runtime --locked`,
`cargo test -p coconsole --features tokio-multithread --test tokio_multithread --locked`,
and by resolving `cargo tree -p coconsole --no-default-features -e normal,build`
without the feature, which contains no Tokio.

Each invocation that selects a handler builds one invocation-scoped execution
context at dispatch and releases it when the invocation ends; help and version
create none. The context carries the application identity, the selected command
path, the execution mode selected for that invocation (asynchronous execution
availability derives from the mode at validation; no capability snapshot is
stored on the context), and the dispatch phase reached so far. Internal dispatch
threads it through the sync and asynchronous invoke functions, and only the
dispatcher advances its phase, forward only: it starts at `Before`, advances to
`Handler` once every before hook has succeeded (#206), to `After` once the
handler outcome exists (#207), and to `Finally` at the end of every initiated
invocation (#208). Cancellation consumes this same context rather than adding a
parallel one (#211): the context owns the invocation's `CancellationToken`, and
clones of one context share that token while keeping independent metadata and
phase. The context is an owned value with no global or thread-local state, no
registry, and no lookup by type or name, so it is not a service locator:
injected services keep resolving through the frozen registry adapters already
receive, and concurrent invocations cannot observe or mutate each other's
context state. Verify with `cargo test -p coconsole-core --locked lifecycle` and
`cargo test -p coconsole --test execution_context --locked`.

### SPEC-14

**Cancellation and panics.** Cancellation is cooperative; it does not guarantee
that blocking code can be interrupted. Resource release follows Rust's RAII.
Panics retain natural Rust behavior and MUST NOT be converted into ordinary
business errors. Do not promise hook execution after abrupt termination.

**Cancellation primitives (implemented, #211).** `CancellationToken`
(`coconsole-core::lifecycle`, re-exported by the facade) is a cloneable,
std-only handle whose clones share one state: `cancel()` requests
cancellation idempotently, `is_cancelled()` observes it synchronously, and
`cancelled().await` resolves once any clone has requested it. Each
`ExecutionContext` owns one token; generated adapters receive a clone of
it, never the context. Handlers and hooks opt in with a single
`#[cancellation] token: CancellationToken` parameter (bare marker, at most
one, the token type named in the signature); expansion consumes the marker
and never resolves it from the frozen registry. Dispatch observes
cancellation at entry (after parsing and global binding) and again before
the handler once before hooks have succeeded: an already-cancelled
invocation runs no before hooks or handler on the entry path, skips the
handler on the pre-handler path, still runs finally hooks (#208), and
fails primarily with `CommandError::general("invocation cancelled")`
(exit 1; this slice adds no distinct error kind). Work that observes
cancellation while running returns its own error, and resources it holds
release through the normal return/drop path. Dropping the execution
future mid-work still runs only RAII cleanup, never finally hooks.
Verify with `cargo test -p coconsole-core --locked lifecycle` and
`cargo test -p coconsole --test cooperative_cancellation --locked`.

**Signal bridging (implemented, #212).** The facade's optional `signals`
feature adds `Application::signals()`, a declarative opt-in made on the
draft before the application publishes (parallel to
`tokio_multithread()`), plus an optional `ctrlc` dependency of the facade
only — `coconsole-core` stays free of platform and signal dependencies.
When an opted-in application runs through a process entry point (`run`,
`run_async`, `run_tokio`; root and command tree alike), the bridge
installs its handler once per process before execution and translates
supported signals into a cancellation request on the active invocation's
token, observed exactly like any other cancellation above. A signal
arriving after installation but before the invocation context registers
its token is remembered and cancels that token on registration; the
registration is detached when the invocation finishes. Support matrix:

| Platform | Supported signals | Configuration |
| --- | --- | --- |
| Linux, macOS and other Unix | SIGINT, SIGTERM, SIGHUP | `signals` feature + `Application::signals()` |
| Windows | Console Ctrl+C and Ctrl+Break events (no SIGTERM equivalent exists) | `signals` feature + `Application::signals()` |

Without the feature or the opt-in no handler is installed and default signal
disposition applies; the runtime-free core is unaffected either way. The handler
is installed once per process and cannot be uninstalled, so in a process that
runs an opted-in invocation first, a later invocation without the opt-in is not
cancelled by the bridge, but the signal does not restore default disposition
either: it is absorbed. The normal one-invocation-per-process shape is
unaffected. If installation fails — for example the consumer already installed
their own handler — the invocation does not run and the entry point reports a
general failure (`failed to install signal handler: ...`, exit 1) without
touching the existing handler. Signal handling requests cooperative cancellation
only: it does not promise forced termination of blocking work, hook execution
after abrupt termination, or any supervisor behavior. Verify with
`cargo test -p coconsole --no-default-features --features signals --lib --locked signals`
and
`cargo test -p coconsole --no-default-features --features signals --test signal_cancellation --locked`
(live-signal cases run on Unix; the sync, async and Tokio entry paths are each
exercised against a real child process signal).

**Graceful shutdown (implemented, #213).** A shutdown request is not a
separate mechanism: it is cooperative cancellation on the active
invocation's shared token, delivered by the signals bridge above or by a
token clone the consumer holds. Shutdown during execution gives in-flight
work the documented opportunity to finish or finalize at its own
observation points (`is_cancelled()` polling or `cancelled().await`); the
outcome that work then returns is its own — success stays success and its
error stays primary — while an invocation already cancelled at entry or
before the handler still skips the handler, runs finally hooks, and fails
with `invocation cancelled` (#211). Resource release at the shutdown
boundary follows the approved order: RAII in handler scope as the
observing work returns or drops, then finally hooks in reverse
registration order (#208), with secondary failures reported without
replacing the primary outcome (#209). Repeated requests are deterministic
no-ops after the first: requests arriving during finalization never force
termination, interrupt blocking work, or skip a remaining finally hook.
Requests after completion are likewise no-ops — the finished token keeps
its cancelled state but is dead, the signals bridge detaches and forgets
any remembered signal, and the next invocation starts from a fresh,
uncancelled token. Dropping the execution future mid-work still runs only
RAII cleanup, never finally hooks (#211); panics keep natural behavior.
Nothing here promises interruption of blocking operations or a
framework-owned supervisor loop: consumers own their loops and choose how
promptly their work observes the token. Verify with
`cargo test -p coconsole --test graceful_shutdown --locked` and the
live-signal suite above, including the second-signal-during-finalization
case.

### SPEC-15

**Lifecycle hooks.** Use annotated functions and generated adapters. Run
before hooks in registration order; run after and finally in reverse order.
If a before hook fails, do not invoke the handler and finalize initiated hooks.
After hooks observe, not replace or mutate, the handler result. Preserve the
primary error and report secondary finalization errors without replacing it.
When no primary failure exists, the first secondary failure in deterministic
order fixes the process exit status and every secondary failure is reported
(decided in #209; see the precedence paragraph below). Hook
pairing/eligibility and adapter inputs are decided (#206–#208,

## 205/#211; see the dispatch paragraphs below): after hooks run only once

a handler outcome exists, finally hooks close every initiated
invocation, and hook descriptors carry no pairing metadata, so no
pairing eligibility is invented; adapter inputs are exactly the frozen
registry plus the invocation's cancellation token, which generated
adapters hand to `#[cancellation]` parameters and never resolve from
the registry. Cancellation points are decided in #211 (see SPEC-14).
Output timing relative to finalization is decided in the
commit-order paragraph below (P4, #28): deferred — no framework
output commits before finalization completes.

**Hook descriptors and adapters (implemented).** `#[before]`, `#[after]`, and
`#[finally]` on a sync or async function preserve the function and emit a typed
`HookDescriptor` companion (`<name>::HOOK`) carrying `HookMetadata` (declared
name, kind) and the execution mode. Supported parameters are none, owned
dependency parameters (the command injection classification, without CLI
markers or borrowed parameters), and at most one `#[cancellation]`
`CancellationToken` parameter (#211); the return must be
`Result<(), CommandError>`, and unsupported shapes are rejected by the macro
with spanned diagnostics. Register companions through
`Hooks::register`/`Hooks::compose` to obtain an ordered `HookSet`;
registering the same (kind, name) twice is rejected at compose.

Each companion also carries a generated erased adapter (`SyncHookAdapter` or
`AsyncHookAdapter`, exactly one per the declared mode) that the registry
stores on the hook's `HookEntry`. Decided in #205 and extended in #211:
adapter inputs are the frozen service registry (`Option<&FrozenServices>`)
plus the invocation's cancellation token (`CancellationToken`), which
generated adapters hand to `#[cancellation]` parameters and never resolve
from the registry. Owned parameters
are resolved from it by parameter-name identity, exactly like command
injection: a missing registry for a required parameter is a typed
`CommandError`, optional parameters resolve to `None`, and a sync hook whose
dependencies reach an async-only service is rejected before any service is
constructed. The async adapter returns an unpolled `Send` future borrowing
the registry; polling is the caller's executor job. An execution context is
not passed to hooks and is not an injectable parameter type.

**Before-hook dispatch (implemented, #206).** Supply the validated set at
composition through `Application::hooks(HookSet)` (standalone root and
command-tree applications alike; the nested `__internal` executors receive
the set as a parameter). After parsing and global binding, dispatch runs
the registered before hooks in registration order before the handler
adapter, resolving their parameters from the application's frozen registry.
The synchronous path runs synchronous adapters only: an asynchronous before
hook is rejected by name without being polled, mirroring an asynchronous
handler on that path. The asynchronous and Tokio paths run synchronous
hooks inline and await asynchronous ones through the caller's executor,
preserving the mode selected for the invocation. The first failure stops
dispatch — later before hooks and the handler never run — and the hook's
`CommandError` is returned verbatim as the primary failure. Help and
version invocations run no hooks. The invocation context stays
dispatcher-owned: it starts at `Before`, advances to `Handler` only once
every before hook has succeeded, and to `After` once the handler outcome
exists; it is not delivered to hook adapters. Finally dispatch (#208,
below) closes every initiated path, and secondary-failure reporting
(#209, below) retains any failure those finalizers report. Verify with
`cargo test -p coconsole --test before_hook_dispatch --locked` and, with
the Tokio feature, `--test before_hook_tokio`.

**After-hook dispatch (implemented, #207).** Once the handler outcome
exists — successful, a boxed command-result failure, or an adapter
failure — dispatch runs the registered after hooks in reverse
registration order at the `After` phase boundary, on the synchronous,
asynchronous, and Tokio paths alike (root and nested). After hooks
receive the frozen registry only, like before hooks; the outcome is not
passed to them and they cannot mutate it. Every registered after hook
runs: an individual after-hook failure never replaces the primary result
or error and never skips the remaining hooks, for both successful and
failed handlers. On the synchronous path an asynchronous after hook is
never polled and does not run (polling would switch modes; rejecting it
would replace the primary outcome), while synchronous after hooks still
run in reverse order. A failed before hook, a globals-binding failure,
and help/version produce no handler outcome, so no after hooks run there.
After-hook failures are retained as secondary failures and exposed per
the precedence paragraph below (#209). Verify with
`cargo test -p coconsole --test after_hook_dispatch --locked` and, with
the Tokio feature, `--test after_hook_tokio`.

**Finally-hook dispatch (implemented, #208).** Once dispatch is entered
for a selected handler — the invocation context exists — dispatch runs
the registered finally hooks in reverse registration order at the
`Finally` phase boundary, on the synchronous, asynchronous, and Tokio
paths alike (root and nested). That covers every primary outcome:
handler success or failure, a failing before hook (the handler and the
after hooks do not run there), a failed global binding, and a missing
execution path. All registered finally hooks run — descriptors carry no
pairing metadata, so no pairing eligibility is invented — receiving the
frozen registry only, like before and after hooks. An individual
finalizer failure never replaces the primary result or error and never
skips the remaining finalizers: failures are collected as
`SecondaryFailure` at the `Finally` phase and exposed per the
precedence paragraph below (#209).
On the synchronous path an asynchronous finally hook is never polled
and does not run, while synchronous finally hooks still run in reverse
order — including when an asynchronous before hook is rejected unpolled
on that path. Help, version, and parse errors never enter dispatch, so
they run no hooks; panics keep natural Rust unwinding (SPEC-14) and no
finally execution is promised after abrupt termination. Verify with
`cargo test -p coconsole --test finally_hook_dispatch --locked` and,
with the Tokio feature, `--test finally_hook_tokio`.

**Secondary-failure precedence and reporting (implemented, #209).** Dispatch
returns the primary outcome — handler success, a boxed handler failure, or the
first failure that stopped dispatch (global binding, before hook, adapter, or a
failed advance to the `Handler` phase) — verbatim, alongside every secondary
failure as a `SecondaryFailure` (phase plus `CommandError`). A failed advance to
`After` or `Finally`, once the primary outcome already exists, is secondary at
that phase, recorded before that phase's hooks, and never replaces the primary
outcome (#305); failures in user code itself are not converted and keep natural
panic behavior (SPEC-14). Secondary order is deterministic execution order:
after-hook failures first, in reverse registration order, then finally-hook
failures, in reverse registration order. An asynchronous after/finally hook
skipped unpolled on the synchronous path does not run and reports no failure.
The crate-internal `execute_*_full` executors retain the `(primary, secondary)`
pair for the application paths; the plain `execute_*` entry points keep their
earlier signatures and discard secondaries. On the process paths (`run`,
`run_async`, `run_tokio`), the primary outcome renders first; each secondary
then follows on stderr as one `{phase} hook failure: {message}` line (phase
`after` or `finally`). Exit status: a primary failure keeps its classified code;
with no primary failure (success or explicit exit), the first secondary failure
fixes the status; with neither, the primary status stands (SPEC-17). Verify with
`cargo test -p coconsole --lib --locked secondary_failure_reporting_tests` and,
with the Tokio feature,
`cargo test -p coconsole --lib --features tokio --locked secondary_failure_reporting_tokio_tests`.

**Integrated invocation lifecycle (implemented, #215).** Every supported entry
point — `run`, `run_async`, `run_tokio`, and the in-process `try_run_with_args`
on either composed application type — runs one lifecycle for a selected leaf, in
this order: parse typed inputs (a parse failure is primary and runs no hooks,
services, or handler) and bind globals (a binding failure is primary inside
dispatch: no before hooks or handler run, finally hooks still finalize); on the
synchronous path the mode check then rejects asynchronous leaves without polling
them, after binding exactly as on the asynchronous path (#215); entry
cancellation check; before hooks in registration order (the first failure is
primary and skips the handler and the after hooks); pre-handler cancellation
check; the handler with injected services resolved from the frozen registry;
after hooks in reverse order; finally hooks in reverse order on every initiated
invocation. Only when dispatch has fully completed — finally hooks included —
does rendering commit output: the primary outcome renders first, each secondary
follows as one `{phase} hook failure: {message}` line on stderr, and the status
precedence above applies, on process streams and captured output alike. Help and
version never enter dispatch: on every entry point they render display text with
no hooks, no service construction, and no runtime started. Cancellation and
shutdown integrate as cooperative observation of the invocation token at the
documented points (SPEC-14, #211–#213); dropping the caller-polled future
mid-work still runs only RAII cleanup. This render-after-finalization timing is
the current implemented output/finalization boundary; whether any output may be
committed before finalization completes was the open POC-04 / Stage 06.18
commit-order question, decided in the commit-order paragraph below (P4, #28):
the framework commits no output before finalization completes, in text and
machine renderings alike. Verify with
`cargo test -p coconsole --test lifecycle_integration --locked` and, with the
Tokio multithread flavor,
`cargo test -p coconsole --features tokio-multithread --test lifecycle_integration --locked`;
the suite also runs under default features, so a sync-only application needs no
Tokio.

**Commit order (P4, decided in #28 — deferred retained).** Stage 06 owns this
decision (#29 spike, POC-04). The candidates are where the primary outcome
commits relative to finalization: **deferred** (current #215: after finally
hooks), **early** (right after the handler, before after hooks), and **between**
(after after hooks, before finally hooks). In all three, secondary diagnostics
report after the primary renders and the exit status is decided last under the
precedence above. Evidence was captured from the current code through the
process entry point with stdout and stderr merged into one stream (hook markers
are flushed consumer writes), so commit position is directly observable
(`crates/coconsole/tests/commit_ordering.rs`: production pins plus merged-stream
traces, cross-checking the deferred order). Candidate orders were evaluated
analytically by replaying the precedence and render rules above over those
traces; no candidate order is implemented in production code (an earlier
isolated model probe was removed in the #58 test dedup — this table is the
record). The machine cell, added in #28 after the #48 document landed, commits
likewise: the success payload and the single folded error document appear only
after the finally marker in merged-stream `--json` traces. A commit-time output
failure follows the Stage 06.17 matrix (#56): in both renderings a stdout commit
failure supersedes the secondary-fixed status, and a stderr commit failure stops
further framework writes with the decided status standing. `!` marks a failing
hook/handler; `COMMIT` is the framework render of the primary outcome:

| Case | Deferred (current) | Early | Between |
| --- | --- | --- | --- |
| Handler succeeds, finally fails | handler → finally! → COMMIT stdout → diag → exit 7 | handler → COMMIT stdout → finally! → diag → exit 7 | handler → after → COMMIT stdout → finally! → diag → exit 7 |
| Handler fails, finally fails | handler! → finally! → COMMIT stderr → diag → exit 1 | handler! → COMMIT stderr → finally! → diag → exit 1 | handler! → after → COMMIT stderr → finally! → diag → exit 1 |
| Finally fails, no primary payload | handler → finally! → COMMIT (nothing) → diag → exit 7 | COMMIT position unobservable (no bytes) → exit 7 | same as early → exit 7 |
| After fails, finally fails | handler → after! → finally! → COMMIT stdout → diags → exit 2 | handler → COMMIT stdout → after! → finally! → diags → exit 2 | handler → after! → COMMIT stdout → finally! → diag → exit 2 |
| Explicit handler output | explicit → finally! → COMMIT stdout → diag → exit 7 | explicit → COMMIT stdout → finally! → diag → exit 7 | explicit → after → COMMIT stdout → finally! → diag → exit 7 |

Discriminators, each pinned by the probe: (1) the completed
`(stdout, stderr, exit)` triple is identical under all three orders
for every case — the orders differ only in when bytes become
observable; (2) at the moment finally runs, early and between have
already exposed the success payload on stdout, so a streaming
consumer could act on success bytes from an invocation that exits
7 (or 2); deferred has exposed nothing of the primary yet; (3)
explicit consumer output during the handler precedes finally in
every order and is irrevocable in all of them — deferring the
framework render cannot make invocation output atomic, and no order
changes that; (4) after hooks receive no result and cannot mutate
it (#207), and finally cannot improve the primary outcome, so
committing earlier buys no correctness, only exposure timing.
**Decision (#28, Stage 06 sole owner): retain deferred
(render-after-finalization).** Delta from the implemented #215 behavior:
none in timing, triples, or status precedence — this paragraph is the
normative recording of that boundary, plus two explicit
boundaries: consumer writes that bypass the framework render are
already committed when written (SPEC-16), and if finally panics or
hangs the deferred primary render is lost with it (SPEC-14: panics
keep natural behavior; a finally failure inside the contract
returns `Err`). Accepted cost: the final payload is exposed only
after finalization completes. Revisit trigger: a streaming
return-value mode under ADR-15, which would reopen this paragraph
before any early commit is introduced. The implemented order stands as
described in the integrated-lifecycle paragraph above; this decision
changes no behavior. Verify with
`cargo test -p coconsole --test commit_ordering --locked`.

**Planned execution (implemented, #224).** A planned command splits its
domain work in two: preparation builds an immutable plan (`Plan` in
`coconsole-core::lifecycle`: `requires_confirmation` and a hard
`protection_error`, both defaulting to no requirement) without mutating
domain state, and only apply — which consumes the plan by value — may
change domain state. The runtime alone owns the authorization gate
(`planned_decision` over an `Authorization` carrying the dry-run,
confirmed, force and interactive inputs): in fixed order, a dry run
simulates before protection or confirmation is evaluated; a protection
error then rejects the plan, and force never bypasses it; an unconfirmed
plan that requires confirmation either needs interaction or, invoked
non-interactively, fails closed with `confirmation required: re-run with
--yes in non-interactive mode` (exit 1, nothing applied); everything else
applies. A handler declares `--dry-run`, `--yes` and `--force` as ordinary
flags, builds the `Authorization` from them (interactive is a
caller-supplied input — the framework performs no terminal detection),
and the facade's synchronous `run_planned` pipeline drives its
prepare/simulate/apply closures through the gate: simulation receives
`&plan` and returns `PlannedOutcome::Simulated` without apply ever
running (the no-side-effects guarantee is that apply does not run;
prepare and simulate are contractually read-only), an interactive
confirmation is asked through the caller's `Confirmer` callback
(declined, unavailable, or failed confirmation applies nothing and its
error is primary), and apply receives the plan plus the `Authorization`
so force/confirmed reach the domain's own conflict policy as inputs, not
as handler-decided gates. One `PlannedOutcome` enum packages both paths
for a consumer that serializes outcomes; the framework renders neither.
A planned handler is an ordinary handler invocation — lifecycle hooks,
output finalization and status precedence wrap the whole pipeline
unchanged. The pipeline is synchronous; an asynchronous planned command
composes the same core gate with its own caller-polled steps (no async
pipeline variant is provided). No reserved global planned flags,
injection marker, or trait-object command API is introduced: the
declarative surface stays the only registration path. Verify with
`cargo test -p coconsole-core --locked lifecycle` and
`cargo test -p coconsole --test planned_execution --locked`.

### SPEC-16

**Stream roles.** Expose a composed `Console` facade. Use stdin for input,
stdout for primary results and stderr for diagnostics. In JSON mode, redirect
auxiliary output to stderr or suppress it; do not mix it with primary JSON
data on stdout. Noninteractive execution MUST NOT hang waiting for input.
The auxiliary-diagnostic routing table is recorded under **Text messages**
below; its machine-mode cells are implemented with the structured error
document (06.13). Do not guarantee machine framing for consumer writes that
bypass framework output APIs.

**Input abstraction (implemented, #9 / 06.01).** The facade exposes
`ConsoleInput`, an input interface over std streams, and the named consumer
of that interface: the minimal stdin read on the concrete `Console` facade
type. `ConsoleInput` is blanket-implemented for `BufRead + Send` sources
(buffered process stdin by default, in-memory cursors in tests) and directly
implementable by custom sources; `Console::with_input` injects a source so
per-test streams need no process-global mutation. `Console::read_line`
mirrors `BufRead::read_line`: it appends to the caller's buffer, returns the
byte count, and returns `0` at end of input. Reads are synchronous and may
block (D31); no readiness polling is performed. I/O failures on the
interactive path propagate as `std::io::Error` unchanged. No prompt
trait or provider exists in Stage 06 (Stage 12 owns prompts); the full
composed facade is 06.04. Verify with
`cargo test -p coconsole --features json --test console_streams --locked`.

**Noninteractive reads (implemented, #25 / 06.15 caller-flag cell, #85
machine-mode cell).**
Caller-supplied interactivity wins (D30): a `Console` composed noninteractive
through `Console::with_interactive(false)` is noninteractive regardless of the
injected terminal snapshot — detection never decides this — and every facade is
interactive by default. A noninteractive `read_line` refuses before the source
is touched with the classified unavailable-input outcome (D44;
[ADR-29](../decisions/ADR-29.md), maintainer decision via the stage coordinator,
2026-12-11): an `std::io::Error` of kind `Unsupported` carrying the fixed
message `input unavailable: noninteractive mode`, pinned by the `noninteractive`
tests. The read keeps its `io::Result` signature; no new error type is
introduced. Nothing is appended and no input is consumed by a refused read, so
an interactive derivation over the same streams still sees every byte. EOF is
not this outcome: on the interactive path an at-EOF source still returns
`Ok(0)`, exactly as 06.01 specified. Interactive reads may block (D31); only the
shared `coconsole-test-support` harness bounds them in tests (D45), with no
readiness polling in `Console`. The machine-mode cell (implemented, #85
behind the #20 mode-API seam) reuses the same outcome with no
caller flag and no parallel mode mechanism: when resolution selects
machine mode for an invocation, a read attempted while that invocation
executes — handler and hook bodies, inside the synchronous dispatch span
or each asynchronous poll segment — refuses before the source is touched
exactly like the caller-flag cell. The refusal is invocation policy, not
facade composition: the composed `Console` singleton is unchanged, an
explicitly interactive derivation does not re-enable reads while the
machine invocation is active, and reads from work a handler spawns
outside its own dispatch segments keep only the composed policy — the
same scoping boundary diagnostic capture documents for machine mode
(06.13). Caller-flag behavior is unchanged: a facade composed
noninteractive refuses in every mode, and detection still never decides
interactivity. Verify with
`cargo test -p coconsole --features json --test noninteractive --locked`.

**Stream management (implemented, #12 / 06.03).** The facade exposes `Streams`,
the three roles behind `Console` in SPEC-16 order: stdin for input behind
`ConsoleInput`, stdout for primary results and stderr for diagnostics behind
`std::io::Write + Send` sinks. `Streams::process()` binds buffered process stdin
and the process stdout/stderr handles; `Streams::new(input, stdout, stderr)`
injects all three roles at once, and `Console::with_streams` composes a
`Console` from them while `Console::with_input` keeps its 06.01 meaning
(injected stdin, process outputs). Construction performs no I/O. The named
consumers are `Console::read_line` and the new `Console::write_stdout` /
`Console::write_stderr`, each writing all bytes and flushing; I/O failures
propagate as `std::io::Error` unchanged, with no status classification invented
here (06.17 owns output-failure mapping). Injecting the streams at the
application composition root for handler use is delivered by 06.04 (below); this
slice does not change the single pipeline's sink binding, so the process entry
points keep their locked process streams and the captured entry point keeps its
buffers. The shared test harness lives in the dev-only `coconsole-test-support`
crate — in-memory stream fixtures and the bounded timeout the noninteractive
cases will use — and is not public API. Verify with
`cargo test -p coconsole --features json --test console_streams --locked`.

**Console facade (implemented, #13 / 06.04).** The composed facade owns the
three stream roles behind per-stream locks and the capability snapshot supplied
at composition (`Console::with_streams_and_capabilities`; availability lookup
keeps the first boundary for a capability). Each role lock is held only for the
synchronous read or write-and-flush inside one call and dropped before the call
returns, so no lock is held across an `await` point (D33); `Console` is
`Clone + Send + Sync` with `&self` methods, and clones share the same locked
streams. Handlers receive the facade through frozen-service injection as a
shared singleton (`Arc<Console>` built once at the composition root over
`Console::with_streams`); the single text pipeline keeps its process/captured
sink binding. A facade composed with `with_streams` has an empty capability
snapshot by contract (`capability` returns `None`); composition that must expose
availability supplies the snapshot via `with_streams_and_capabilities`. The
composition attribute is renamed `#[console]` to `#[cli]` (D9/D52, breaking):
the facade keeps the name `Console`, and the old name remains only as a
migration diagnostic pointing at `#[cli]`. No prompt provider, trait, or
dependency is introduced (D32; Stage 12 owns prompts). Verify with
`cargo test -p coconsole --features json --test console_streams --test console_handler_injection --locked`
and `python3 crates/coconsole-macros/tests/run-fixtures.py` (the `cli-migration`
case). **Text messages (implemented, #14 / 06.05).** Info, warning and error
messages are diagnostics with one routing table — level × mode × result:

| Level | Text mode, success or failure | Machine mode, success | Machine mode, failure |
| --- | --- | --- | --- |
| Info | stderr | suppressed | folded into the error document |
| Warning | stderr | suppressed | folded into the error document |
| Error | stderr | suppressed | folded into the error document |

In text mode the result does not change the route: every level goes to
stderr and stdout stays untouched, because stdout is reserved for primary
results (info on stdout would corrupt machine output once machine mode
renders the same invocation). In machine mode a failure's diagnostics fold
into the versioned error document on stderr (D5), so the machine stream
stays one parseable document; on success no error document exists to fold
into and successful payloads carry no mandatory envelope (SPEC-17), so
messages are suppressed rather than mixed into the machine stream. The
machine cells are recorded policy here and are implemented, with tests per
level and mode, alongside that document (#22) and the mode API that selects
it (#20): handler `Console` messages during a machine-mode invocation are
captured per invocation (06.13, #23; maintainer decision via the stage
coordinator, 2026-12-11; ADR-28 Accepted, #86) and reach the
pipeline as folded diagnostics,
suppressed on success and folded into the error document on failure.
Capture follows the invocation's own execution flow (per poll segment
on asynchronous paths); messages issued outside that flow — from work
the handler spawns itself (tasks or OS threads, which execute outside
the invocation's poll segments) — keep the text-mode write-through.

The implemented text surface is `MessageLevel` (`Info`, `Warning`,
`Error`) behind `Console`: `Console::message(level, text)` plus `info` /
`warning` / `error` shortcuts. Each message takes the stderr role lock,
writes all bytes to stderr and flushes before returning, like the raw
stream writes, and propagates the sink's `io` error
unchanged; no exit-status classification is invented here (06.17). Message
termination is owned by this slice and shared behind the pipeline: a
message ends with exactly one `\n` — added when missing, never doubled
when present, interior bytes unchanged, an empty message a single blank
line. A diagnostic folded into the machine error document carries the
message text without its terminator (exactly one trailing `\n` removed
when present), because termination frames the written form while the
document carries message content. The pipeline's own primary and
secondary diagnostics terminate
through the same helper (`text_output`), so handler messages and framework
diagnostics cannot diverge. The raw `write_stdout` / `write_stderr` writes
stay verbatim and unframed. Native-return termination keeps its own
SPEC-17 policy (06.08); this section neither restates nor overrides it.
Verify with
`cargo test -p coconsole --features json --test console_streams --locked`
and `cargo test -p coconsole --test text_output --locked`.

**Terminal capabilities (implemented, #15 / 06.06).** The facade
owns `TerminalCapabilities`, the snapshot computed once at
composition: per-role terminal flags for stdin, stdout and stderr
plus `TerminalEnvironment`, the five environment values styling
needs (`NO_COLOR`, `TERM`, `CLICOLOR`, `CLICOLOR_FORCE`,
`FORCE_COLOR`, raw and presence-faithful: present-but-empty stays
distinct from absent). `TerminalCapabilities::process()` is the
only constructor that reads process globals (`std::io::IsTerminal`
on the std handles and those variables, once); `::new` takes every
value explicitly, so tests inject capability true/false and
environment values without process globals, and a caller-supplied
snapshot wins over detection (D30). `Console` carries the snapshot
beside the streams (`terminal_capabilities()`; clones share it):
`Console::new()` detects it from the process streams, while
`with_streams`/`with_input`/`with_streams_and_capabilities` carry
the nonterminal default, since detection cannot be recovered from
boxed injected streams — composition needing detection supplies it
via `with_streams_and_terminal_capabilities`. No read or write path
re-reads `IsTerminal` or the environment; precedence over the
captured values belongs to 06.07. This snapshot is the terminal
record only, distinct from the 06.04 feature-availability snapshot.
Verify with
`cargo test -p coconsole --features json --test console_streams --locked`.

**ANSI styling (implemented, #16 / 06.07).** The facade renderer styles framed
text messages (`Console::message` and its level shortcuts) when the target
stream is styled under the D34 precedence, evaluated per stream role from the
injected snapshot and the facade's `ColorChoice`: machine > `CLICOLOR_FORCE` /
`FORCE_COLOR` > explicit override > `NO_COLOR` > `CLICOLOR` / `TERM` > stream
capability. Variable semantics: within the force slot `CLICOLOR_FORCE` is
consulted first (any value other than `"0"` forces on; `"0"` forces nothing and
falls through), then a present `FORCE_COLOR` decides outright (`"0"` forces off,
above even an explicit override; any other value, including empty, forces on);
below the force slot a present `NO_COLOR` (any value, including empty) forces
off, `CLICOLOR="0"` and `TERM="dumb"` force off, and all else falls through to
the stream's terminal flag. Styling wraps the message in its level color (info
cyan, warning yellow, error red) with a reset before the single terminator; an
empty message stays a plain blank line. Raw `write_stdout` / `write_stderr`
writes are never styled or stripped, and the pipeline's own primary/secondary
diagnostics carry no snapshot or choice yet, so they stay plain — styling
applies to the facade message surface only. `ColorChoice::Machine` is
facade-local staging for machine mode until the P1 mode API wires
invocation-level modes in: it guarantees this facade never emits ANSI, even with
force variables set, which is the machine cell this slice can honestly own (the
full machine disposition remains 06.13). On Windows, activating VT mutates
console mode — the documented exception to the no-global-mutation rule (D35):
each styled handle is registered process-wide with its saved mode and a holder
count: the first holder sets `ENABLE_VIRTUAL_TERMINAL_PROCESSING`, later holders
join the registration, and the saved mode restores when the last holder drops —
and only for composition-owned process streams (`Streams::process`). Injected
streams never trigger a console-mode mutation, and the test suite runs on
injected streams, so it cannot touch the runner's real console mode. The
workspace lint is `unsafe_code = "deny"` so this VT module is the single
sanctioned `unsafe` site. Verify with
`cargo test -p coconsole --features json --test console_streams --locked` and
`cargo check -p coconsole --target x86_64-pc-windows-gnu --locked`.

**Mixed-mode activation (proposed amendment, #21 / package P1).** This
section is a proposal for the concrete activation API decided in outline
by D12/D13: mixed global, per-call, and per-command-disable activation
with precedence command > per-call > global > text. It is pending
maintainer acceptance through the ADR change process
(`docs/decisions/change-process.md`); merging the change that records
it only files the proposal and is not its acceptance. This section
governs nothing until a numbered ADR recording this activation API is
Accepted and the normative text is revised in that same change, and
the syntax below is illustrative until the implementing issue adds
compile-pass and compile-fail fixtures for `OutputMode`, the per-call
siblings, and `#[command(machine = false)]`. No behavior exists until
the implementing issue (06.11) lands it, and this proposal changes no
code, framing, or error schema:
ADR-15 (06.12/06.13) still owns machine framing and the structured error
document, and package P2 owns the per-return-shape payload rules in
SPEC-17 (decided inputs restated there: `()` and `ExitCode` emit no
machine payload, a native `String` is verbatim, text-only custom output
is rejected before the handler, and help/version stay display text on
stdout — D14–D17). What this section proposes is only how the resolved
mode — text or machine — is selected for one invocation. The identity
of the global layer — a framework-reserved `--json` flag, not a
composition-root setting — was confirmed by the maintainer via the
stage coordinator on 2026-12-11, grounded in ADR-07 (JSON built in
according to feature; global flags usable before or after subcommands,
with collisions rejected); the concrete shapes below are this
proposal's, pending that same ADR acceptance.

The three layers, in precedence order:

| Layer | Source | Effect when it decides |
| --- | --- | --- |
| Command | `#[command(machine = false)]` on the selected leaf | Text, whatever the lower layers say |
| Per-call | `OutputMode` passed to an execution entry point | That mode, for this invocation only |
| Global | Reserved `--json` global flag present in argv | Machine |
| Default | Neither layer above decides | Text |

#### Global layer: the reserved `--json` flag

Machine mode is selected for a process invocation by a
framework-reserved boolean global flag, `--json`: long spelling only, no
short alias in this proposal (short spellings stay available to
applications; `-h`/`-V` already belong to help/version). It is usable
before or after the subcommand and on a standalone root application,
like every other global flag, because the facade parser projects each
global on each scope node rather than relying on Clap propagation
(`crates/coconsole/src/parser.rs`, `Scope::clap` / `clap_arg`).

The flag is built in, not declared. It is not part of the
`#[cli(globals = FlagGroup)]` declaration: the renamed `#[cli]`
attribute requires exactly one globals option naming a flag-group type
and installs it through `declare_console_globals`
(`crates/coconsole-macros/src/cli.rs:9-56`,
`crates/coconsole/src/commands.rs:158-173`), and that mechanism is for
application flags a handler binds. `--json` binds to no handler
parameter; it is framework output policy, so its descriptor is
parser-neutral core metadata — a new built-in switch input, not an
existing `help`/`version` descriptor (there is no such core
metadata; reserved spellings live today in `Scope::validate`) —
which the facade parser projects onto each scope (as it projects the
built-in `--help` argument in `Scope::clap`) and collects as plain data
on the normalized invocation: a boolean the dispatcher can read and no
generated binder can consume, instead of an entry in the invocation's
bindable options map (`Invocation`,
`crates/coconsole/src/parser.rs:119-150`). The core defines the
descriptor and its spelling rule as plain data; the facade consumes
both — no parser type flows into the facade's rendering layer, and no
facade type flows into the parser's inputs. The duplicate-globals
diagnostic is unaffected: the built-in flag is not installed through
`DeclaredGlobals`, so it neither counts as the one declared group nor
triggers the duplicate state.

The flag (and its reservation, below) exists only with the `json`
cargo feature. In a text-only build there is no built-in `--json`
argument: an undeclared `--json` is an ordinary unknown argument
(invalid usage), and an application may still declare its own `--json`
flag with its own meaning, which the framework then ignores for
rendering. The built-in flag follows ordinary Clap boolean-global
semantics (ADR-31): it is resolved as present at any scope level and
never inserted into the bindable options map, but repeating it within
one scope level is invalid usage (exit 2), exactly like an application
boolean global; `tool --json subcommand --json` still selects machine
mode because each scope projects its own occurrence.

With the optional `color` cargo feature, help and parse-error text
carries Clap styles on terminals; captured output, machine rendering
and non-terminal streams are always plain (ADR-31).

When the feature is on, the spelling `json` is reserved at every scope:
an application input — in the `#[cli]` globals group or in any command,
including grouped members — whose long name or alias is `json` fails
parser construction with the existing reserved-spelling failure
(`reserved option '--json' in scope '<name>'`, general failure, exit 1,
before parsing, hooks, services, or handler), exactly as `--help` at
any scope and `--version` at the root are already reserved in
`Scope::validate` (`crates/coconsole/src/parser.rs`). Reserving at
parser construction covers the standalone root (which has no
`#[cli]` function and no globals group) and every command tree through
the one site that already owns reserved spellings; a second,
compose-time check is not proposed.

#### Per-call layer: an `OutputMode` at the execution boundary

Embedding callers select the mode per invocation with a new facade enum
`OutputMode { Text, Machine }` (text is the type's default), passed to
additive sibling entry points on both composed application types —
never by changing an existing signature:

| Existing entry point | Per-call sibling |
| --- | --- |
| `run(self)` | `run_with_output_mode(self, mode)` |
| `run_async(self)` | `run_async_with_output_mode(self, mode)` |
| `run_tokio(self)` (tokio feature) | `run_tokio_with_output_mode(self, mode)` |
| `try_run_with_args(&self, args)` | `try_run_with_args_and_output_mode(&self, args, mode)` |

(`RootApplication` and `CommandApplication` in
`crates/coconsole/src/application.rs`: `run`/`run_async`/`run_tokio`/
`try_run_with_args` pairs.) The siblings cover the process entry points
(synchronous, caller-polled asynchronous, and framework-owned Tokio)
and the captured in-process entry point (which keeps its current
synchronous/Tokio-multithread flavor dispatch); resolution is identical
on every path and only sink binding differs, as on the single pipeline
today (SPEC-17). An application whose entry point must always answer in
machine mode (for example a stdio tool) calls the sibling with
`Machine` from its own `main` — that is the composition-root intent,
expressed per call, without adding a fourth activation layer the
decided precedence does not enumerate.

Absence is not `Text`. The existing entry points pass no per-call layer
at all, so `--json` still decides on those paths (a process caller of
`run()` must be able to be selected by the flag); only an explicit
sibling with `OutputMode::Text` overrides the flag back to text, and an
explicit `Machine` selects machine mode even when argv has no `--json`
(the shape in-process tests and persistent consumers in SPEC-23 use,
instead of forging argv). Internally the crate-private `execute_*_full`
executors gain one `Option<OutputMode>` layer (`None` from the existing
entry points), following the `__internal` inventory rule of package
D38 before any such signature moves.

#### Command layer: `#[command(machine = false)]` disables machine mode

A leaf command opts out of machine mode by declaring
`machine = false` in its existing `#[command(...)]` options, beside
`name`/`aliases` (`Naming::parse` in
`crates/coconsole-macros/src/command.rs` today accepts exactly those
two name-value options and rejects duplicates and unknown options with
spanned diagnostics; `machine` joins that grammar). Only the boolean
literal `false` is accepted: `machine = true`, a non-boolean value, a
duplicate `machine` option, and any unknown option are compile errors,
so there is no declaration that force-enables machine mode at command
level in this proposal — activation belongs to the flag and per-call
layers, and a command can only refuse it. The macro emits the choice
into the generated `CommandMetadata` (core,
`crates/coconsole-core/src/metadata.rs`) as a `machine_disabled` flag
defaulting to `false`, chained onto the metadata construction the way
`resolve_names` is chained today, so every existing descriptor keeps
its current meaning unchanged. The named-reuse registration form
(`#[command(reuse = ..., name = "...")]` on a unit struct) accepts the
same option and applies it to that registration only; the reused
handler's own declaration is unchanged for other registrations. Groups
declare no disable: a group is a scope, not a leaf, and the selected
leaf's declaration is the only command layer.

When the selected leaf declares `machine = false`, the resolved mode is
text regardless of the per-call value and the flag. That is precedence
resolution, not a conflict error, and the command-disable layer is
evaluated before the `json` feature gate: the invocation runs normally
and renders as text even when the feature is off (help/version
rendering is text under every layer, D17, and is unaffected either
way).

#### Resolution point, defaults, and failure modes

Resolution happens in the facade after parsing selects a leaf and its descriptor
is known, before before-hooks and the handler: the resolved mode is a named
field on the synchronous and asynchronous dispatch inputs
(`SyncDispatch`/`AsyncDispatch` in `crates/coconsole/src/dispatch.rs`, which
already carry per-path named fields such as the sync path's precomputed
`mode_rejection`), and the rendering stage receives it with the outcome after
finalization, on the render-after-finalization boundary (SPEC-15 P4, decided
in #28: the outcome commits only after finalization completes). The core
`ExecutionContext` is not extended: its `mode` is the synchronous/asynchronous
`ExecutionMode`, the context is never passed to hooks or adapters, and output
mode is a facade rendering policy, not dispatch metadata consumers observe. Two
consequences are owned elsewhere and only bounded here: the
text-only-custom-output rejection before the handler (D16) reads the resolved
mode, and machine mode making `Console` reads noninteractive (06.15) consumes it
when that slice wires the injected facade; neither mechanism is specified by
this proposal.

Defaults and failures:

| Case | Outcome |
| --- | --- |
| No layer decides | Text (current behavior, unchanged) |
| `machine = false` plus per-call `Machine` and/or `--json` | Text; invocation otherwise normal |
| Per-call `Machine` on a leaf that does not declare `machine = false`, `json` feature off | Primary failure before the handler (no before-hooks or handler; finally hooks still finalize, as for a globals-binding failure), exit 1, text diagnostic on stderr, nothing on stdout |
| `--json` undeclared, `json` feature off | Ordinary unknown argument: invalid usage, exit 2 (existing parser behavior) |
| Application declares `--json`/`json` alias, feature on | Reserved-spelling failure at parser construction, exit 1 (above) |
| `machine = true`, non-boolean, or duplicate `machine` | Compile error at the declaration, no binary |
| Parse failure with a `--json` token present | Invalid-usage text path, unchanged; no argv pre-scan selects the error rendering (a value or a token after `--` could forge it), and machine error documents are ADR-15/06.12 scope |
| Help or version under any layer selection | Display text on stdout, no hooks, services, handler, or runtime (D17, existing) |
| Resolved machine mode with text-only custom output | Rejected before the handler (D16; mechanics owned by P2/06.11) |

#### Composition with the facade, the parser, and `ColorChoice::Machine`

Nothing crosses a crate boundary it does not already cross. The core
carries only plain data — the reserved `--json` descriptor and spelling
rule, the metadata `machine_disabled` flag, and the invocation's
flag-present boolean — with no rendering, styling, or serialization
added to `coconsole-core` (crate ownership, plan/06): the parser
projects the reserved core metadata, and the facade consumes it. The
facade parser module, which today imports Clap and core metadata and
neither `Console` nor the text pipeline
(`crates/coconsole/src/parser.rs` imports), gains no facade rendering
dependency: it reports presence, and resolution lives in execution and
dispatch. The resolved mode selects the machine stage of the one
output pipeline in `crates/coconsole/src/text_output.rs`
(`run_text_pipeline` behind `write_process_result_full` and
`render_captured`); no parallel machine pipeline is introduced, and
the synchronous/asynchronous and process/captured paths share the
resolution exactly as they share rendering today.

`ColorChoice::Machine` (`crates/coconsole/src/console.rs`, owned by
06.07 as facade-local staging until this API) keeps its current
contract and public name: a `Console` composed with it never styles,
whatever the environment says, because machine outranks every signal
in the D34 precedence (`styling_decision` returns false for it before
consulting force variables). Invocation mode selection neither reads
nor writes any handler's `Console` choice, and never mutates the
shared composition-root `Console` singleton to carry a per-invocation
mode — concurrent invocations could not observe each other's mode
otherwise (SPEC-13's no-shared-context rule). Under a resolved machine
mode the staging value becomes redundant for pipeline output — machine
disposition (suppression on success, folding into the error document
on failure, per the 06.05 routing table above) already forbids styling
— and this proposal neither deprecates nor removes
`ColorChoice::Machine`; removing a public staging value, if ever
wanted, is a separate breaking record, not a clause of this amendment.

#### Migration

Existing composition files need no change: `#[cli]` globals groups,
`#[command]` declarations without the new option, and every current
entry-point call keep their meaning (absent option, absent per-call
layer). The one intentional break is the reserved spelling: an
application that today declares its own `--json` flag (or a `json`
alias) breaks when the `json` feature is enabled, by design of the
reservation. Migration is to delete the application's flag and its
handler parameter and use the framework flag; an application that must
keep incompatible `--json` semantics keeps the feature off, where the
spelling is unreserved and its own flag works. Enabling the feature is
therefore the breaking step, and it is already sequenced: the facade
`Cargo.toml` currently carries `json` in `default` backing the
serializer for derived JSON-capable custom output (#19) while its
machine-output consumption stays reserved wiring, and 06.11/package
P8 removes
it from the default feature set (`json` opt-in only, D18) — until that
lands, the built-in flag exists in default builds once 06.11
implements this section. The `cli-migration` macro fixture from the
`#[console]` → `#[cli]` rename (#13) is unaffected; the implementing
issue adds compile-pass and compile-fail macro fixtures for
`machine = false` beside the existing ones.

#### Alternatives considered and rejected

D12/D13 already rejected each single layer alone; this proposal records
why, in the concrete shapes above:

- **Composition-root-only** (a declarative setter on the `Application`
  draft, parallel to `signals()`/`tokio_multithread()` in
  `crates/coconsole/src/application.rs`): rejected alone because the
  end user of a released binary — the consumer machine mode exists
  for — has no process-level caller to pass anything, and a
  developer-fixed mode cannot answer per invocation. The always-machine
  composition intent remains available per call from the application's
  own `main`, without a fourth layer.
- **Global-flag-only**: rejected alone because in-process consumers
  (captured runs, tests, SPEC-23 persistent loops) select behavior
  programmatically; forcing them to forge a `--json` argv token to get
  the rendering they are capturing couples the embedding API to argv
  spelling and gives programmatic callers no typed override — including
  forcing text over a flag present in recorded argv.
- **Per-call-only**: rejected alone because a real CLI invocation has
  no embedding caller: the flag is the process invocation's only
  selection channel, and without it every application would hand-roll
  its own `--json` parsing — the parallel manual API ADR-01 forbids.
- **An options-struct parameter** replacing the entry-point signatures:
  rejected as a breaking generalization for one field; additive
  siblings keep every existing call compiling.
- **A separate `#[no_machine]` attribute**: rejected because
  `#[command(...)]` already owns a validated options grammar with
  spanned duplicate/unknown diagnostics; a second activation attribute
  would need new activation-count rules beside the existing
  `#[command]`/`#[before]`/`#[after]`/`#[finally]` exclusivity checks.
- **`machine = true` force-enable at command level**: rejected in this
  proposal because only disable was decided, and a command force-enable
  would outrank an explicit per-call `Text` from the embedding caller
  that is driving the invocation (tests, harnesses).
- **Environment-variable or argv pre-scan activation**: rejected
  because per-read process-global lookup contradicts the injected
  snapshot pattern (D30), and pre-scanning argv for `--json` before
  parsing is forgeable by flag-like values and tokens after `--`.

When 06.11 implements this section, its slice gate is the
`machine_output` target named in plan/06 (Slice C), extended with the
activation cases above: reserved-spelling rejection, flag
before/after the subcommand and on a standalone root, per-call forcing
in both directions on process and captured paths, command disable
outranking both, help/version unchanged, and the feature-off rows.

**Implementation evidence (06.11, #20).** The shapes above are
implemented at the execution boundary: the reserved `--json` flag
projected on every scope with the `json` feature, `OutputMode`
per-call siblings on both composed application types, and
`#[command(machine = false)]` (handler and named-reuse forms) feeding
the metadata `machine_disabled` flag, resolved in the executors
before before-hooks and carried on the dispatch inputs to the single
output pipeline. Compile-pass/fail fixtures for the macro grammar
live beside the existing ones (`machine-mode` /
`invalid-machine-mode`); the activation and success truth-table
cases live in `crates/coconsole/tests/machine_output.rs`. Error
rows initially staged by #20 as text diagnostics were migrated at
ordered-merge integration to the ADR-28 structured document seam
(#22): one versioned (`1.0.0`) document as the whole stderr
payload, folded secondaries/diagnostics, `error: null` when only
secondaries exist, and no document on success. Success payloads
are terminated exactly once (added only when missing), consistent
with the text path; that framing was ratified as final by the
maintainer via the stage coordinator on 2026-12-11 (06.13, #23).
ADR-28 is Accepted in the register (#86). The proposal caveat
above is unchanged: this section governs nothing until a
numbered ADR recording this activation API is Accepted and the
normative text is revised in that same change. Verify with
`cargo test -p coconsole --features json --test machine_output --locked`,
`cargo test -p coconsole --locked` (no `json`), and
`python3 crates/coconsole-macros/tests/run-fixtures.py`.

#### SPEC-17

**Results and status.** Support native `()`, `String`, `ExitCode`, and
compatible `Result<T, E>`. Provide custom output via `CommandOutput` and an
optional derive, with JSON gated by its capability. Successful JSON MUST be
the direct data, not a mandatory envelope. Structured errors are sent to
stderr. Standard exit codes are 0 for success, 1 for general failure and 2
for invalid usage; custom codes are permitted. Returning `()` or `ExitCode`
does not by itself specify a JSON payload, and the error object
shape is the versioned document recorded under ADR-28 (Accepted, #86;
see Structured machine errors below and
[POC-05](open-evidence.md#poc-05)).

The minimum text boundary normalizes native results (including aliases) to
the core outcome contract. It writes successful or display text unchanged
to stdout, keeps a unit result and an explicit exit status silent, and ends
diagnostics on stderr with a newline. The minimum compatible fallible form
is a plain `Result<T, CommandError>`. Classified errors map
to 1, 2, or a validated custom status; custom codes are range-checked
at construction (see the exit-code paragraph below), so an
out-of-range or clashing code is rejected there rather than silently
truncated or collapsed at rendering. The minimal synchronous executor
rejects unsupported native return types before invoking the selected handler;
help and version remain display-only. Panics and write failures are not
ordinary command results. Custom output and machine framing are separate work.

**Native returns and line termination (06.08, #17; P2 amendment).** The
compatible native handler returns are `()`, `String`, `ExitCode`, and
`Result<T, CommandError>` where `T` is one of those three, plus any user type
preserving through the internal `NativeValue` seam; custom values using the
public `CommandOutput` trait normalize through `normalize_command_output` at the
same stage; no other error type is compatible. A type alias behaves exactly like
its underlying type by Rust type identity. The typed handler value reaches the
output layer preserved, not stringified: an `ExitCode` success arrives as an
explicit status, never as text. Compatibility is rejected at compile time at the
generated adapter and, for erased registrations that bypass that adapter, by a
runtime guard before the handler runs, so an unsupported shape never invokes the
handler. This amendment is a proposal pending maintainer acceptance through the
ADR change process (`docs/decisions/change-process.md` §§2–3); merging the
change that records it only files the proposal and is not its acceptance. It
governs nothing until a numbered ADR recording these native-return rules is
Accepted and the normative text is revised in that same change, and until the
implementing integration adds its fixtures; only an Accepted ADR governs in the
interim (see Precedence in this directory's README).

Native-return termination belongs to this slice and covers the text path
only: a non-empty `String` is written verbatim with exactly one trailing
`\n` added only when it is missing — interior bytes and an existing
terminator are unchanged and never doubled. `()` and an empty `String`
write nothing, and `ExitCode` writes nothing and yields the binary
status of the exit-code paragraph below (06.14, D25), not its
specific code. The text-mode truth-table inputs recorded for the machine-mode
table in 06.11 are: `()` → no stdout, status 0; non-empty `String` →
terminated text on stdout, status 0; empty `String` → no stdout, status
0; `ExitCode(c)` → no stdout, status 0 when `c` is `ExitCode::SUCCESS`
and status 1 otherwise; `Ok(T)` → the row for `T`;
`Err(CommandError)` → the terminated diagnostic on stderr with its
classified status; an unsupported erased shape → the unsupported-return
diagnostic on stderr with general-failure status. Machine-mode payload
cells for these shapes were implemented by 06.11 (#20) through the
same pipeline: `()`/empty `String`/`ExitCode` emit no payload, a
native `String` is verbatim, and a JSON-capable custom value emits
its JSON payload, each terminated exactly once by the pipeline
(added only when missing, never doubled). This success framing —
one payload per invocation, terminated once — was ratified as the
final framing by the maintainer via the stage coordinator on
2026-12-11 (06.13, #23); no new framing, field, or schema is
introduced by that ratification. Error cells emit the ADR-28
structured document (#22, migrated at ordered-merge integration;
see the SPEC-16 implementation note); ADR-28 is Accepted in the
register (#86). Verify with
`cargo test -p coconsole --features json --test command_output --locked`,
`cargo test -p coconsole --features json --test text_output --locked`,
and `python3 crates/coconsole-macros/tests/run-fixtures.py`.

**Exit-code construction and reduction (implemented, #24 / 06.14;
D24-D26).** `CommandError::custom(code, message)` is fallible: it
returns `Result<CommandError, InvalidCustomCode>`, where
`InvalidCustomCode` carries the rejected code. Valid custom codes are
`3..=127` on Unix and other non-Windows platforms and `3..=255`
excluding `141` on Windows; codes `0`, `1`, and `2` (the standard
success, general-failure, and invalid-usage meanings), the Unix
signal reserves `128+n`, and Windows `141` are rejected at
construction on their platform. The standard meanings are unchanged:
general failure maps to 1 and `invalid_usage` maps to 2, and a
validated custom code keeps its value as the process status in both
text and machine rendering — in machine mode the status returned is
the `exit_code` the single ADR-28 document reports, with no
post-document collapse and no second stderr line. A native `ExitCode`
return, by contrast, reduces to binary success/failure in both
renderings (D25): status 0 for `ExitCode::SUCCESS` and status 1 for
every non-zero code; this reduction applies to native `ExitCode`
returns only and never rewrites a classified failure's code.
Broken-pipe, partial-write, and flush-failure classes are owned by
06.17 (#27) in the output-failure paragraph below; they are not
`CommandError` codes and never enter this mapping. Verify construction
pass/fail per platform rule, the standard/custom document rows, and
the text-mode reduction with
`cargo test -p coconsole --features json --test text_output --locked`
and `cargo test -p coconsole --features json --test machine_output --locked`;
both platform rules are unit-proven on any host and exercised through
the public constructor on the host platform in CI (Linux and Windows).

**Output failure handling (implemented, #27 / 06.17; D36-D37;
[ADR-32](../decisions/ADR-32.md)).** Framework pipeline writes — success and
display payloads, primary and secondary diagnostics, and the machine error
document — are classified at the rendering stage per stream and failure class,
and each such write flushes after writing, so a returned write is a delivered
write. An `Interrupted` write or flush retries in place on stdout and is not a
failure; on stderr an `Interrupted` error is a stderr failure like any other.
The classes are an immediate write failure (no byte accepted), a partial write
(bytes accepted, then an error; accepted bytes cannot be retracted), and a flush
failure. Rendering failures of the pipeline itself are these stream failures:
payloads and documents are built in memory before any write, so no other render
error reaches a stream. The status/diagnostic matrix is:

| Stream | Failure class | Status | Diagnostic |
| --- | --- | --- | --- |
| stdout | immediate `BrokenPipe` (write or flush) | 141 | class line (text) or folded field (machine) |
| stdout | partial write, any error kind | 1 (failure) | partial-write line naming the accepted count |
| stdout | other write or flush failure | 1 (failure) | write or flush line |
| stderr | any class | the status already decided stands | none; no further write is attempted |

Precedence: the invocation's intended status (primary `CommandError`
code, else the first secondary's, else the binary outcome status) is
decided before any write. A primary failure writes no stdout, so a
stdout failure can only supersede a success or secondary status —
the payload was not delivered — while secondary failures still
report where stderr accepts writes. In text rendering the
output-failure diagnostic leads the stderr reporting and secondary
lines follow; in machine rendering the same diagnostic text folds
into the versioned document's `diagnostics` as an `error` entry
(appended after the handler diagnostics folded on failure), with
`error: null` when no primary `CommandError` exists, so stderr
stays the one parseable document. The 141/1 mapping is the process
status this matrix fixes; it is distinct from a general failure
(status 1 with no output diagnostic) even where the numbers meet.
A stderr failure — writing a diagnostic, a secondary line, the
document, or flushing any of them — stops all further framework
writes with no retry (D37); attempting the diagnostic on the
broken stream would only recurse. Detection is by
`io::ErrorKind::BrokenPipe`, which the standard library maps from
the operating system error on Linux, Windows, and macOS alike, so
the matrix itself is platform-independent and 141 is representable
on every platform (on Windows it is the one reserved code, D26);
unrepresentable `CommandError` codes remain construction failures
(06.14) and never enter this matrix. Consumer writes through the
`Console` facade (`write_stdout`, `write_stderr`, messages) are
not framework pipeline writes: their `io` errors propagate to the
handler unchanged (06.03), and classifying them stays the
handler's decision. Verify with
`cargo test -p coconsole --features json --test text_output --locked`
and `cargo test -p coconsole --features json --test machine_output --locked`;
the synthetic-sink matrix runs on every CI platform (Linux, Windows,
and macOS in CI since #52); the macOS results — including the real
closed-pipe row — are recorded in
[experiments/06-17-macos-output-failure](../../experiments/06-17-macos-output-failure/README.md)
(#88, D41), which names the classes that remain synthetic-only or
otherwise uncovered on macOS rather than claimed.

**Single output pipeline (implemented internally, #10 / 06.02).** Every
framework text write runs through one internal pipeline in the facade's
`text_output` module: the dispatch result is normalized to the core
outcome contract (display text verbatim, native returns by type identity,
classified errors unchanged), then rendered and written with
secondary-failure reporting, then mapped to the process status. The
process entry point and the in-process captured entry point share every
stage and differ only in sink binding, so no second
rendering path exists. `__internal::render_text` remains the
generated-code entry into the rendering stage for an already-normalized
outcome. This slice adds no public output interface: typed native values
reach the normalization stage preserved since 06.08 (above). The
typed-secret redaction boundary (06.16, #26) is implemented at that same
normalization stage, before serialization and any framework stream write,
and is facade-owned (D23; core stays free of the mechanism): a handler
return that is, wraps (`Ok(...)`), preserves as a custom output carrying,
or chains as an error source a typed `Secret<T>` fails the invocation as
a `general_failure` (exit 1) with the fixed message `typed secret reached
command output` — no new error kind and no ADR-28 schema change — emitting
no secret bytes in text mode or in the one machine document. `Secret<T>`
implements `CommandOutput` with `JSON_CAPABLE = false` and rendering that
never emits the wrapped value. The guarantee covers typed values only
(D22): a raw `String`, a `Display`-only value not wrapped in `Secret`, a
secret unwrapped (via `expose()`) into a custom rendering or an error
message/`Display` without the `Secret` in its source chain, an unmarked
custom wrapper leaking through its own rendering, and consumer writes
that bypass the framework output APIs are documented bypasses. Injectable
streams landed separately on the
`Console` facade in 06.03 without changing this pipeline's sink
binding; wiring them into the application entry points is 06.04.
Verify with
`cargo test -p coconsole --test text_output --locked`.

**Custom command output (implemented, #18 / 06.09).** The facade owns the
`CommandOutput` trait (D19); core stays free of rendering and serialization.
Text rendering is always available through `render_text` (`None` is silent);
JSON capability is the associated constant `JSON_CAPABLE`, queryable as
`<T as CommandOutput>::JSON_CAPABLE` on the type before any handler runs (D53),
and defaults to `false`. `render_json` returns already-serialized JSON text with
a `None` default, so no serde type appears in the trait signature and a
text-only type needs no serializer in its dependency graph; consuming the
payload for machine output is implemented behind the facade `json` feature
(06.11, #20): the value is captured unstringified at the normalization stage
(`normalize_command_output_preserved`), and machine-mode rejection of a
text-only return happens before the handler in the generated adapter guard. On
the text path a custom value enters the single pipeline at its internal
output-normalization stage, which is also the seam typed-value preservation
(#17) attaches to; it adds no parallel output API. The intermediate
`CommandResult` alias is removed everywhere (core definition, facade re-export,
and the planned-execution signatures, which now spell `Result<T, CommandError>`;
type identity is unchanged); the derive is implemented separately (#19, below).
Verify with
`cargo test -p coconsole --no-default-features --test command_output_trait --locked`
and
`cargo test -p coconsole --features json --test command_output_trait --locked`.

**Output derive (implemented, #19 / 06.10).** The unconditional derive in
`coconsole-macros` (no feature gate, D54; re-exported by the facade under the
trait's name in the macro namespace) generates a `CommandOutput` implementation
referencing the resolved facade trait path, so Cargo renames of the facade keep
working. A bare derive is text-only: the capability constant is `false`,
`render_text` delegates to the type's `std::fmt::Display` implementation, and no
serializer enters the dependency graph; a type without `Display` fails to
compile. The type-level `#[coconsole(json)]` helper — confirmed by the
maintainer via the stage coordinator on 2026-12-11 — opts into JSON capability:
the constant is `true` and `render_json` delegates to the facade's internal
serializer, whose `serde_core`/`serde_json` dependencies exist only under the
facade `json` feature, so a JSON-opted type compiled without that feature fails
to compile instead of silently degrading to text. The type supplies its own
`serde::Serialize` implementation (typically a serde derive beside this one);
which fields serialize and how they are named or skipped stay serde's grammar,
and the derive declares no field attributes. Beside the rendering
implementation, the derive also generates the preservation implementation the
handler-return contract requires, so a derived type is a valid handler return in
plain, `Result`, sync and async shapes with no hand-written glue (#63); a
hand-written preservation implementation beside the derive is a
duplicate-implementation compile error, and hand-written `CommandOutput`
implementations keep their manual preservation implementation unchanged. `json`
accepts the bare spelling or a boolean value (`json = false` is the explicit
text-only spelling); unknown, duplicate and non-boolean uses are spanned compile
errors. Consuming the payload for machine output remains behind the `json`
feature (#20). Verify with
`cargo test -p coconsole --no-default-features --test command_output_trait --locked`,
`cargo test -p coconsole --features json --test command_output_trait --locked`,
`python3 crates/coconsole-macros/tests/run-fixtures.py`, and
`python3 scripts/check_architecture.py` (the minimal facade tree resolves no
serde package).

**Structured machine errors (#22 / package P3; ADR-28 Accepted, #86).**
The error object shape above is the versioned document
decided under [ADR-28](../decisions/ADR-28.md) (maintainer
decision via the stage coordinator, 2026-12-11) and accepted for
issue #86 through the ADR change process
(`docs/decisions/change-process.md`); this text is revised in
that same acceptance change. The facade types below implement
that accepted decision.

In machine rendering a failure emits exactly one JSON document
as the whole stderr payload, terminated once by the pipeline:
`version` (semver string, initially `1.0.0`), `error` (the mapped
primary `CommandError` — `kind` spelled `invalid_usage`,
`general_failure`, or `custom` from the core values, plus
`message`, `exit_code`, and `source` when core carries one — or
`null` when only secondaries failed), `secondary_failures`
(`phase`, `kind`, `message`, `exit_code` per entry, in
deterministic execution order), and `diagnostics` (`level`,
`message` per entry). Both arrays are always present. A document
is emitted only on failure (primary, or secondaries alone with
`error` null and the first secondary fixing the status
(SPEC-15 #209); success emits none and machine diagnostics are suppressed
on success (SPEC-16 routing table, D5). Parse failures and
help/version stay on the text path. Semver governance: major
removes, renames, or retypes a field or changes framing/kind
spelling; minor adds optional fields; patch changes no shape —
consumers tolerate unknown fields. The facade owns the document
type and mapping (`MachineErrorDocument` in `machine_error`);
core stays serialization-free (D21). Mode activation that
selects machine rendering is #20; handler `Console` diagnostics
capture into the folded set is implemented by 06.13 (#23) behind
that activation: each machine-mode invocation captures only its
own handler diagnostics (per-invocation isolation; maintainer
decision via the stage coordinator, 2026-12-11; ADR-28 Accepted, #86)
— suppressed on success, folded on failure — while text mode keeps
the write-through routing above unchanged.
Verify with
`cargo test -p coconsole --features json --test machine_output --locked`.

#### SPEC-23

**Persistent consumers.** Workers and daemons own their loops. The framework
only supplies signals, cooperative cancellation and lifecycle behavior. It
does not supervise processes or schedule work. REPL support is deferred
pending demonstrated demand.

A composed application is reusable across repeated in-process invocations:
`try_run_with_args` borrows the application on both composed types
(`RootApplication` and `CommandApplication`) instead of consuming it, so
consumer code can call it again for the next unit of work while owning polling,
scheduling, restart and supervision policy itself. Each call is one independent
invocation — a fresh cancellation token, per-call hooks and service resolution —
over the shared frozen registry. There is no framework loop, supervisor,
scheduler, queue engine or daemon manager behind the pair. With the `signals`
opt-in, the bridge is installed for the duration of each in-process call, so a
supported signal cancels the in-flight invocation exactly as on the process
entry points; between calls, shutdown is governed by the consumer's own loop
condition. The process entry points (`run`, `run_async`, `run_tokio`) keep their
consuming one-shot shape. Verify with
`cargo test -p coconsole --test persistent_application --locked` and, with the
`signals` feature,
`cargo test -p coconsole --features signals --test signal_cancellation --locked signal_cancels_the_waiting_iteration_of_a_consumer_loop`.

#### SPEC-27

**Optional prompt provider.** Interactive prompting is optional. Inquire is the
sole official provider; third parties may implement the public, provider-neutral
PromptProvider extension contract without depending on Clap or Inquire. The
application composition root is the sole declarative registration point
(including standalone root applications). At most one provider is selected and
instantiated per application before execution; its identity is immutable for the
application's lifetime. No command/group overrides, DI replacements, hooks,
flags, environment/config switches, runtime setters or fallback providers.
Isolated tests may compose a different application root, never replace a running
provider. Contracts must be usable without pulling Inquire into the dependency
graph. Validate capabilities before execution and reject duplicate
registrations. Exact feature names, signatures and construction mechanics
require evidence; no parallel manual registration API. Implementation of
advanced prompting remains post-MVP (Stage 12); Stage 06 preserves the boundary.
