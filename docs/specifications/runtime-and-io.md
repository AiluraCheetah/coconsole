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

The opt-in Tokio integration is the `tokio` feature of the `coconsole`
facade; it depends on Tokio only when enabled, so a synchronous build
resolves no Tokio dependency and the synchronous `run` contract is
unchanged. With the feature, `run_tokio` on either application type owns a
runtime for the call: it parses first (help and version return display text
without starting a runtime), builds the runtime of the flavor declared
before running — `current_thread` by default, or `multi_thread` when the
application opted in with `.tokio_multithread()` under the
`tokio-multithread` feature (`tokio` plus Tokio's `rt-multi-thread`; the
declared choice fails rather than silently downgrading when that feature
is off) — drives the asynchronous path with `block_on`, and drops the
runtime before returning its status. The opt-in may be declared on the
application draft before composition, or set afterwards through the
`tokio_multithread(&mut self)` setter both composed application types
expose symmetrically (#308: symmetrize the setters and amend this
sentence, over removing the post-composition setter and keeping the
draft-only shape). A composed setter needs `&mut` access while the entry
points consume the application or borrow it for an in-flight invocation,
so the flavor cannot change while an invocation is running; between
repeated in-process invocations the holder of `&mut` may change it for
later calls. Multithread is never the default flavor. Runtime creation is therefore framework-owned exactly for that
call. Calling `run_tokio` from a thread with a Tokio runtime already
current fails as a general failure without creating a nested runtime and
without polling the handler: Coconsole never silently creates nested
runtimes or `block_on`s from inside one. An application invoked from an
existing runtime reuses that runtime instead by polling `run_async` on
it, which remains the caller-polled path above.
Verify with `cargo test -p coconsole --features tokio --test tokio_runtime --locked`,
`cargo test -p coconsole --features tokio-multithread --test tokio_multithread --locked`,
and by resolving `cargo tree -p coconsole --no-default-features -e normal,build`
without the feature, which contains no Tokio.

Each invocation that selects a handler builds one invocation-scoped
execution context at dispatch and releases it when the invocation ends;
help and version create none. The context carries the application
identity, the selected command path, the execution mode selected for
that invocation, a capability-boundary snapshot (asynchronous execution
is available exactly on the asynchronous path), and the dispatch phase
reached so far. Internal dispatch threads it through the sync and
asynchronous invoke functions, and only the dispatcher advances its
phase, forward only: it starts at `Before`, advances to `Handler` once
every before hook has succeeded (#206), to `After` once the handler
outcome exists (#207), and to `Finally` at the end of every initiated
invocation (#208). Cancellation consumes this same context rather
than adding a parallel one (#211): the context owns the invocation's
`CancellationToken`, and clones of one context share that token while
keeping independent metadata and phase. The context is an owned value with no global or thread-local
state, no registry, and no lookup by type or name, so it is not a
service locator: injected services keep resolving through the frozen
registry adapters already receive, and concurrent invocations cannot
observe or mutate each other's context state.
Verify with `cargo test -p coconsole-core --locked lifecycle` and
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

Without the feature or the opt-in no handler is installed and default
signal disposition applies; the runtime-free core is unaffected either
way. The handler is installed once per process and cannot be
uninstalled, so in a process that runs an opted-in invocation first, a
later invocation without the opt-in is not cancelled by the bridge, but
the signal does not restore default disposition either: it is absorbed.
The normal one-invocation-per-process shape is unaffected. If installation fails — for example the consumer already installed
their own handler — the invocation does not run and the entry point
reports a general failure (`failed to install signal handler: ...`,
exit 1) without touching the existing handler. Signal handling requests
cooperative cancellation only: it does not promise forced termination
of blocking work, hook execution after abrupt termination, or any
supervisor behavior. Verify with
`cargo test -p coconsole --no-default-features --features signals --lib --locked signals` and
`cargo test -p coconsole --no-default-features --features signals --test signal_cancellation --locked`
(live-signal cases run on Unix; the sync, async and Tokio entry paths are
each exercised against a real child process signal).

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
Output timing relative to finalization is proposed in the
commit-order paragraph below (P4) and remains undecided until that
proposal is accepted.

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
returns the primary outcome — handler success, a boxed handler failure, or
the first failure that stopped dispatch (global binding, before hook,
adapter, or a failed advance to the `Handler` phase) — verbatim, alongside
every secondary failure as a `SecondaryFailure` (phase plus
`CommandError`). A failed advance to
`After` or `Finally`, once the primary outcome already exists, is
secondary at that phase, recorded before that phase's hooks, and never
replaces the primary outcome (#305); failures in user code itself are
not converted and keep natural panic behavior (SPEC-14). Secondary order is
deterministic execution order: after-hook failures first, in reverse
registration order, then finally-hook failures, in reverse registration
order. An asynchronous after/finally hook skipped unpolled on the
synchronous path does not run and reports no failure. The crate-internal
`execute_*_full` executors retain the `(primary, secondary)` pair for
the application paths; the plain `execute_*` entry points keep their
earlier signatures and discard secondaries. On the process paths (`run`,
`run_async`, `run_tokio`), the primary outcome renders first; each secondary then
follows on stderr as one `{phase} hook failure: {message}` line (phase
`after` or `finally`). Exit status: a primary failure keeps its classified
code; with no primary failure (success or explicit exit), the first
secondary failure fixes the status; with neither, the primary status
stands (SPEC-17). Verify with
`cargo test -p coconsole --lib --locked secondary_failure_reporting_tests` and,
with the Tokio feature,
`cargo test -p coconsole --lib --features tokio --locked secondary_failure_reporting_tokio_tests`.

**Integrated invocation lifecycle (implemented, #215).** Every supported
entry point — `run`, `run_async`, `run_tokio`, and the in-process
`try_run_with_args` on either composed application type — runs one lifecycle
for a selected leaf, in this order: parse typed inputs (a parse failure is
primary and runs no hooks, services, or handler) and bind globals (a binding
failure is primary inside dispatch: no before hooks or handler run, finally
hooks still finalize); on the synchronous path the mode check then rejects
asynchronous leaves without polling them, after binding exactly as on the
asynchronous path (#215); entry cancellation check; before hooks in
registration order (the first failure is primary and skips the handler and
the after hooks); pre-handler cancellation check; the handler with injected
services resolved from the frozen registry; after hooks in reverse order;
finally hooks in reverse order on every initiated invocation. Only when
dispatch has fully completed — finally hooks included — does rendering
commit output: the primary outcome renders first, each secondary follows as
one `{phase} hook failure: {message}` line on stderr, and the status
precedence above applies, on process streams and captured output alike.
Help and version never enter dispatch: on every entry point they render
display text with no hooks, no service construction, and no runtime started.
Cancellation and shutdown integrate as cooperative observation of the
invocation token at the documented points (SPEC-14, #211–#213); dropping the
caller-polled future mid-work still runs only RAII cleanup. This
render-after-finalization timing is the current implemented
output/finalization boundary; whether any output may be committed before
finalization completes was the open POC-04 / Stage 06.18 commit-order
question, proposed for decision in the commit-order paragraph below
(P4) and not decided until that proposal is accepted. Verify with
`cargo test -p coconsole --test lifecycle_integration --locked` and, with the
Tokio multithread flavor,
`cargo test -p coconsole --features tokio-multithread --test lifecycle_integration --locked`;
the suite also runs under default features, so a sync-only application needs
no Tokio.

**Commit order (P4 proposal — pending acceptance; merge accepts).**
Stage 06 owns this decision (#29 spike, POC-04). The candidates are
where the primary outcome commits relative to finalization:
**deferred** (current #215: after finally hooks), **early** (right
after the handler, before after hooks), and **between** (after after
hooks, before finally hooks). In all three, secondary diagnostics
report after the primary renders and the exit status is decided
last under the precedence above. Evidence was captured from the
current code through the process entry point with stdout and stderr
merged into one stream (hook markers are flushed consumer writes),
so commit position is directly observable; candidate orders ran
only in an isolated model probe replaying the precedence and render
rules above (`crates/coconsole/tests/commit_ordering.rs`, whose
deferred policy is cross-checked against the production pins there).
`!` marks a failing hook/handler; `COMMIT` is the framework render
of the primary outcome:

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
**Recommendation for review: retain deferred (render-after-finalization)
if accepted.** Delta from the implemented #215 behavior: none
in timing, triples, or status precedence — the change is normative
recording of the previously open boundary, plus two explicit
boundaries: consumer writes that bypass the framework render are
already committed when written (SPEC-16), and if finally panics or
hangs the deferred primary render is lost with it (SPEC-14: panics
keep natural behavior; a finally failure inside the contract
returns `Err`). Accepted cost: the final payload is exposed only
after finalization completes. Revisit trigger: a streaming
return-value mode under ADR-15, which would reopen this paragraph
before any early commit is introduced. Until this proposal is
accepted, the implemented order stands as described in the
integrated-lifecycle paragraph above. Verify with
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
block (D31); no readiness polling is performed, and the classified
unavailable outcome for noninteractive or machine-mode reads belongs to
06.15. I/O failures propagate as `std::io::Error` unchanged at this slice —
no error classification is invented here. No prompt trait or provider
exists in Stage 06 (Stage 12 owns prompts); the full composed facade is
06.04. Verify with
`cargo test -p coconsole --features json --test console_streams --locked`.

**Stream management (implemented, #12 / 06.03).** The facade exposes
`Streams`, the three roles behind `Console` in SPEC-16 order: stdin for
input behind `ConsoleInput`, stdout for primary results and stderr for
diagnostics behind `std::io::Write + Send` sinks. `Streams::process()`
binds buffered process stdin and the process stdout/stderr handles;
`Streams::new(input, stdout, stderr)` injects all three roles at once,
and `Console::with_streams` composes a `Console` from them while
`Console::with_input` keeps its 06.01 meaning (injected stdin, process
outputs). Construction performs no I/O. The named consumers are
`Console::read_line` and the new `Console::write_stdout` /
`Console::write_stderr`, each writing all bytes and flushing; I/O
failures propagate as `std::io::Error` unchanged, with no status
classification invented here (06.17 owns output-failure mapping).
Injecting the streams at the application composition root for handler
use is delivered by 06.04 (below); this slice does not change the single pipeline's
sink binding, so the process entry points keep their locked process
streams and the captured entry point keeps its buffers. The shared
test harness lives in the dev-only `coconsole-test-support` crate —
in-memory stream fixtures and the bounded timeout the noninteractive
cases will use — and is not public API. Verify with
`cargo test -p coconsole --features json --test console_streams --locked`.

**Console facade (implemented, #13 / 06.04).** The composed facade owns
the three stream roles behind per-stream locks and the capability
snapshot supplied at composition
(`Console::with_streams_and_capabilities`; availability lookup keeps
the first boundary for a capability, as in `ExecutionContext`). Each
role lock is held only for the synchronous read or write-and-flush
inside one call and dropped before the call returns, so no lock is
held across an `await` point (D33); `Console` is `Clone + Send +
Sync` with `&self` methods, and clones share the same locked streams.
Handlers receive the facade through frozen-service injection as a
shared singleton (`Arc<Console>` built once at the composition root
over `Console::with_streams`); the single text pipeline keeps its
process/captured sink binding. A facade composed with `with_streams`
has an empty capability snapshot by contract (`capability` returns
`None`); composition that must expose availability supplies the
snapshot via `with_streams_and_capabilities`. The composition attribute is renamed `#[console]` to
`#[cli]` (D9/D52, breaking): the facade keeps the name `Console`, and
the old name remains only as a migration diagnostic pointing at
`#[cli]`. No prompt provider, trait, or dependency is introduced
(D32; Stage 12 owns prompts). Verify with
`cargo test -p coconsole --features json --test console_streams --test console_handler_injection --locked`
and `python3 crates/coconsole-macros/tests/run-fixtures.py` (the
`cli-migration` case).
**Text messages (implemented, #14 / 06.05).** Info, warning and error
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
level and mode, alongside that document and the mode API that selects it
(ADR-15, 06.13; P1) — neither exists yet, and no mode activation is
introduced by this slice.

The implemented text surface is `MessageLevel` (`Info`, `Warning`,
`Error`) behind `Console`: `Console::message(level, text)` plus `info` /
`warning` / `error` shortcuts. Each message takes the stderr role lock,
writes all bytes to stderr and flushes before returning, like the raw
stream writes, and propagates the sink's `io` error
unchanged; no exit-status classification is invented here (06.17). Message
termination is owned by this slice and shared behind the pipeline: a
message ends with exactly one `\n` — added when missing, never doubled
when present, interior bytes unchanged, an empty message a single blank
line. The pipeline's own primary and secondary diagnostics terminate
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

**ANSI styling (implemented, #16 / 06.07).** The facade renderer
styles framed text messages (`Console::message` and its level
shortcuts) when the target stream is styled under the D34
precedence, evaluated per stream role from the injected snapshot
and the facade's `ColorChoice`: machine > `CLICOLOR_FORCE` /
`FORCE_COLOR` > explicit override > `NO_COLOR` > `CLICOLOR` /
`TERM` > stream capability. Variable semantics: within the force
slot `CLICOLOR_FORCE` is consulted first (any value other than
`"0"` forces on; `"0"` forces nothing and falls through), then a
present `FORCE_COLOR` decides outright (`"0"` forces off, above
even an explicit override; any other value, including empty,
forces on); below the force slot a present `NO_COLOR` (any value,
including empty) forces off, `CLICOLOR="0"` and `TERM="dumb"`
force off, and all else falls through to the stream's terminal
flag. Styling wraps the message in its level color (info cyan,
warning yellow, error red) with a reset before the single
terminator; an empty message stays a plain blank line. Raw
`write_stdout` / `write_stderr` writes are never styled or
stripped, and the pipeline's own primary/secondary diagnostics
carry no snapshot or choice yet, so they stay plain — styling
applies to the facade message surface only. `ColorChoice::Machine`
is facade-local staging for machine mode until the P1 mode API
wires invocation-level modes in: it guarantees this facade never
emits ANSI, even with force variables set, which is the machine
cell this slice can honestly own (the full machine disposition
remains 06.13). On Windows, activating VT mutates console mode —
the documented exception to the no-global-mutation rule (D35):
each styled handle is registered process-wide with its saved
mode and a holder count: the first holder sets
`ENABLE_VIRTUAL_TERMINAL_PROCESSING`, later holders join the
registration, and the saved mode restores when the last holder
drops — and only for composition-owned process streams
(`Streams::process`). Injected streams never trigger a
console-mode mutation, and the test suite runs on injected
streams, so it cannot touch the runner's real console mode. The workspace lint is `unsafe_code = "deny"` so
this VT module is the single sanctioned `unsafe` site. Verify
with
`cargo test -p coconsole --features json --test console_streams --locked`
and `cargo check -p coconsole --target x86_64-pc-windows-gnu --locked`.

#### SPEC-17

**Results and status.** Support native `()`, `String`, `ExitCode`, and
compatible `Result<T, E>`. Provide custom output via `CommandOutput` and an
optional derive, with JSON gated by its capability. Successful JSON MUST be
the direct data, not a mandatory envelope. Structured errors are sent to
stderr. Standard exit codes are 0 for success, 1 for general failure and 2
for invalid usage; custom codes are permitted. Returning `()` or `ExitCode`
does not by itself specify a JSON payload, and the error object shape remains
open. See [POC-05](open-evidence.md#poc-05).

The minimum text boundary normalizes native results (including aliases) to
the core outcome contract. It writes successful or display text unchanged
to stdout, keeps a unit result and an explicit exit status silent, and ends
diagnostics on stderr with a newline. The minimum compatible fallible form
uses `CommandError` (or its `CommandResult<T>` alias). Classified errors map
to 1, 2, or a custom portable status; out-of-range custom statuses are
rejected rather than silently truncated. The minimal synchronous executor
rejects unsupported native return types before invoking the selected handler;
help and version remain display-only. Panics and write failures are not
ordinary command results. Custom output and machine framing are separate work.

**Single output pipeline (implemented internally, #10 / 06.02).** Every
framework text write runs through one internal pipeline in the facade's
`text_output` module: the dispatch result is normalized to the core
outcome contract (display text verbatim, native returns by type identity,
classified errors unchanged), then rendered and written with
secondary-failure reporting, then mapped to the process status. The
process entry point and the in-process captured entry point share every
stage and differ only in sink binding and failure surfacing, so no second
rendering path exists. `__internal::render_text` remains the
generated-code entry into the rendering stage for an already-normalized
outcome. This slice adds no public output interface: typed values
reaching the output layer unchanged (06.08) and the typed-secret
redaction boundary (06.16) attach at the normalization stage and are
not implemented here. Injectable streams landed separately on the
`Console` facade in 06.03 without changing this pipeline's sink
binding; wiring them into the application entry points is 06.04.
Verify with
`cargo test -p coconsole --test text_output --locked`.

#### SPEC-23

**Persistent consumers.** Workers and daemons own their loops. The framework
only supplies signals, cooperative cancellation and lifecycle behavior. It
does not supervise processes or schedule work. REPL support is deferred
pending demonstrated demand.

A composed application is reusable across repeated in-process invocations:
`try_run_with_args` borrows the application on both composed types
(`RootApplication` and `CommandApplication`) instead of consuming it, so
consumer code can call it again for the next unit of work while owning
polling, scheduling, restart and supervision policy itself. Each call is one
independent invocation — a fresh cancellation token, per-call hooks and
service resolution — over the shared frozen registry. There is no framework
loop, supervisor, scheduler, queue engine or daemon manager behind the pair.
With the `signals` opt-in, the bridge is installed for the duration of each
in-process call, so a supported signal cancels the in-flight invocation
exactly as on the process entry points; between calls, shutdown is governed
by the consumer's own loop condition. The process entry points (`run`,
`run_async`, `run_tokio`) keep their consuming one-shot shape. Verify with
`cargo test -p coconsole --test persistent_application --locked` and, with
the `signals` feature,
`cargo test -p coconsole --features signals --test signal_cancellation --locked signal_cancels_the_waiting_iteration_of_a_consumer_loop`.

#### SPEC-27

**Optional prompt provider.** Interactive prompting is optional. Inquire is the sole official provider; third parties may implement the public, provider-neutral PromptProvider extension contract without depending on Clap or Inquire. The application composition root is the sole declarative registration point (including standalone root applications). At most one provider is selected and instantiated per application before execution; its identity is immutable for the application's lifetime. No command/group overrides, DI replacements, hooks, flags, environment/config switches, runtime setters or fallback providers. Isolated tests may compose a different application root, never replace a running provider. Contracts must be usable without pulling Inquire into the dependency graph. Validate capabilities before execution and reject duplicate registrations. Exact feature names, signatures and construction mechanics require evidence; no parallel manual registration API.
Implementation of advanced prompting remains post-MVP (Stage 12); Stage 06 preserves the boundary.
