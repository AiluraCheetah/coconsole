# `__internal` contract inventory

Recorded for issue #11 (spike, D38) before the 06.02 migration and
06.08 typed-value preservation. Line references are to the tree at
recording time; re-verify them before editing against this map.

The `__internal` module is the coordinated generated-code ABI between
`coconsole-macros` (emitter) and the `coconsole` facade (consumer).
Its own doc comment states the contract
(`crates/coconsole/src/lib.rs:74-79`): minimum command contract for
generated code, coordinated with the macros, no semver-stable
manual-API guarantee.

## 1. Facade definition

`crates/coconsole/src/lib.rs:72-317`. **113 exported names**: 102
re-exported (`:81-126`) plus 11 defined locally (`:128-294`).

| Source | Symbols |
| --- | --- |
| `lib.rs:81-86` | `root_descriptor`, `declare_console_globals`, `CommandDescriptor`, `ProjectedOptions`, `generated_command`, `generated_registration`, `project_global_options` |
| `lib.rs:87-93` | `AsyncAdapter`, `GlobalFlags`, `SyncAdapter`, `SyncOutcome`, `execute_nested[_async]`, `execute_root[_async]`, `generated_globals`, `generated_invocation_context`, `missing_service_registry`, `resolve_service_error`, `take_globals`, `validate_sync_handler`; tokio-only: `TokioFlavor`, `execute_nested_tokio`, `execute_root_tokio` |
| `lib.rs:94-98` | `PreparedValueFlag`, `bind_value_flag`, `prepare_value_flag`, `validate_flag_rules`; `AsyncHookAdapter`, `HookDescriptor`, `SyncHookAdapter`, `generated_hook`; `Invocation`, `ParseOutcome`, `Parser` |
| `lib.rs:99-107` | core command/metadata types and `CommandError` |
| `lib.rs:109-126` | `invoke_native`, `invoke_native_async`, `normalize_command_output`, `normalize_native_return`, `render_text`; container (29): `CaptureConstructorFailure`, `ConstructorFailureValue`, `ConstructorMode`, `DependencyKind`, `DependencyOwnership`, `DependencyRequest`, `EraseErrorMessage`, `EraseErrorPayload`, `ErasedAsyncServiceInvoker`, `ErasedErrorValue`, `ErasedInvokeError`, `ErasedServiceInvoker`, `FrozenServices`, `ResolveError`, `ServiceDescriptor`, `ServiceIdentity`, `ServiceIdentityRef`, `ServiceLifetime`, `TypedAsyncServiceInvoker`, `TypedInvokeError`, `TypedServiceInvoker`, `erase_binding`, `erase_binding_async`, `erase_binding_none`, `erase_dependency_error`, `erase_error`, `erase_trait_resolution_error`, `generated_binding`, `generated_binding_with_async`; capability: `Availability`, `Capability`, `CapabilityBoundary`; lifecycle: `AsyncHook`, `CancellationToken`, `ExecutionContext`, `HookDeclaration`, `HookKind`, `HookMetadata`, `LifecyclePhase`, `SecondaryFailure`, `SyncHook`; `CommandOutcome` |
| `lib.rs:128-294` (local) | `ArgumentGroup<T>` (`bind` `:146`, `inputs` `:141`), `generated_args` `:156`, `required_positional` `:164`, `FlagInput` enum `:172`, `flag_switch` `:183`, `required_flag` `:194`, `optional_flag` `:209`, `defaulted_flag` `:226`, `repeatable_flag` `:245`, `optional_repeatable_flag` `:269`, `defaulted_repeatable_flag` `:283` |

## 2. Macro emission map

Resolver: `facade_path` (`crates/coconsole-macros/src/support.rs:118`)
builds the (possibly aliased) absolute facade path. Callers:
`command.rs:42,206`, `cli.rs:48`, `derive_args.rs:69`,
`hook.rs:58`, `service.rs:113`, `container.rs:132,268,289,320`.

| Macro (file) | Emitted `__internal` symbols |
| --- | --- |
| `#[command]` (`command.rs:63,86-87,123-124`; `descriptor.rs:55-61`) | `CommandMetadata`, `CommandIdentity`/`CommandName`/`SchemaVersion`, `PublicInput`, `CommandDescriptor`, `generated_command`, `SyncCommand`/`AsyncCommand`, `SyncInvoker`/`AsyncInvoker`, `CommandDeclaration`; struct reuse (`command.rs:213-214`): `generated_registration` |
| `#[derive(Args)]` (`derive_args.rs:80-91`; `inputs.rs:317-394`; `inputs/bind_impl.rs:28-184`) | `GlobalFlags`, `generated_globals`, `ArgumentGroup`, `generated_args`; `InputKind`, `ShortFlag`, `FlagRules`, `FlagMode`, `Validation`, `CommandName`, `PublicInput::new`, `validate_flag_rules`, `input_conflicts_with_previous`; `CommandError`, `FlagInput`, `required_positional`, `flag_switch`, `required/optional/defaulted_flag`, `repeatable/optional_repeatable/defaulted_repeatable_flag` |
| Handler adapter (`inputs.rs:493-535,607,642-707`) | `ServiceIdentity`, `resolve_service_error`, `erase_trait_resolution_error`, `missing_service_registry`, `take_globals`, `validate_sync_handler`, `Invocation`, `FrozenServices`, `CancellationToken`, `invoke_native` (`:707`), `invoke_native_async` (`:684`). Adapter signatures are spelled inline, **not** via the `SyncAdapter`/`AsyncAdapter` type names |
| `#[cli]` (`cli.rs:53`) | `declare_console_globals` |
| `#[before/after/finally]` (`hook.rs:83-153,220-316,465`) | `HookKind`, `HookMetadata`, `SyncHook`/`AsyncHook`, `HookDeclaration`, `SyncInvoker`/`AsyncInvoker`, `HookDescriptor`, `generated_hook`, `ExecutionMode`, `ServiceIdentity`, `resolve_service_error`, `erase_trait_resolution_error`, `missing_service_registry`, `FrozenServices`, `CancellationToken`, `validate_sync_handler`, `CommandError` |
| `#[service]`/`#[singleton]` (`service.rs:127-645`) | `DependencyOwnership`, `DependencyRequest`, `ServiceIdentity`, `ConstructorMode`, `erase_trait_resolution_error`, `ErasedInvokeError`, `erase_dependency_error`, `TypedInvokeError`, `ErasedErrorValue`, `Typed[Async]ServiceInvoker`, `Erased[Async]ServiceInvoker`, `CaptureConstructorFailure`, `ConstructorFailureValue`, `erase_binding`, `erase_binding_async`, `erase_binding_none`, `ResolveError`, `ServiceDescriptor`, `ServiceLifetime`, `generated_binding[_with_async]`, `EraseErrorMessage/Payload` |
| `#[services]`/`#[commands]`/`#[hooks]`/`app!`/`compose_*` (`container.rs:132-382`) | **No `__internal` emission** — public facade paths only (`#facade::Services`, `#facade::Commands`, `#facade::Hooks`, `compose_services!`/`compose_hooks!`) |

**Parity:** ~68 of the 113 defined names are emitted by macros (the
dynamic `#command`/`#invoker`/`#hook` names resolve in
`descriptor.rs:38-49` and `hook.rs:123-129`). The remaining ~45 are
facade-internal ABI used by the facade itself, not by generated code:
`execute_root*`/`execute_nested*` entry points in their plain form,
`TokioFlavor`, `SyncOutcome`, `Parser`, `ParseOutcome`,
`root_descriptor`, `project_global_options`, `PreparedValueFlag`/
`prepare_value_flag`/`bind_value_flag`, `validate_command_spellings`,
`CommandSpellingCollision`, `normalize_command_output`,
`normalize_native_return`, `render_text`,
`CommandOutcome`, capability types (`Availability`,
`Capability`, `CapabilityBoundary`), facade-only lifecycle types
(`ExecutionContext`, `LifecyclePhase`, `SecondaryFailure`),
`erase_error`, and related container names. (Other lifecycle types —
`HookKind`, `HookMetadata`, `HookDeclaration`, `SyncHook`,
`AsyncHook`, `CancellationToken` — are emitted by the hook macro and
handler adapters, see §2.) Both sets are pinned
(§4); the split matters because the facade-internal set may change
without touching generated code, while the emitted set cannot.

## 3. Stage 05 dispatch/execution signatures

`crates/coconsole/src/execution.rs`, `crates/coconsole/src/dispatch.rs`.

| Signature | Location |
| --- | --- |
| `SyncAdapter = fn(&Invocation, Option<Box<dyn Any>>, Option<&FrozenServices>, CancellationToken) -> Result<Box<dyn Any>, CommandError>` | `execution.rs:57` |
| `AsyncAdapter = for<'a> fn(&'a Invocation, Option<Box<dyn Any>>, Option<&'a FrozenServices>, CancellationToken) -> Pin<Box<dyn Future<Output = Result<Box<dyn Any>, CommandError>> + Send + 'a>>` | `execution.rs:72` |
| `generated_invocation_context(name, input, mode) -> ExecutionContext` | `execution.rs:94` |
| `missing_service_registry(service) -> CommandError` | `execution.rs:172` |
| `validate_sync_handler(services, handler, roots) -> Result<(), CommandError>` | `execution.rs:184` |
| `resolve_service_error<E>(ResolveError<E>) -> CommandError` | `execution.rs:207` |
| `GlobalFlags { inputs, bind: fn(&Invocation) -> Result<Box<dyn Any>, CommandError> }`; `generated_globals` | `execution.rs:216`, `:223` |
| `take_globals<T>(Option<Box<dyn Any>>) -> Result<T, CommandError>` | `execution.rs:232` |
| `SyncOutcome::Display(String)` / `SyncOutcome::Returned(Box<dyn Any>)` | `execution.rs:244-249` |
| `execute_root[_async][_tokio]` (plain) and `execute_root_full` (`pub(crate)`, keeps secondary failures) | `execution.rs:257`, `:274`, `:309`, `:324`, `:365`, `:381` |
| `execute_nested[_async][_tokio]` (plain) and `execute_nested_full` (`pub(crate)`) | `execution.rs:474`, `:493`, `:515`, `:537`, `:562`, `:589` |
| `execute_command_tree_tokio_full`, `execute_command_tree_full`, `execute_command_tree_async_full` | `execution.rs:613`, `:721`, `:809` |
| `execute_application_full` / `_async_full` / `_tokio_full` (`pub(crate)`) | `execution.rs:657`, `:676`, `:698` |
| `generated_command<D>(declaration, read_metadata, Option<SyncAdapter>, Option<AsyncAdapter>) -> CommandDescriptor<D>` | `commands.rs:107` |
| `generated_registration<D>(descriptor, name) -> CommandDescriptor<D>` | `commands.rs:124` |
| `SyncHookAdapter` / `AsyncHookAdapter`; `generated_hook` | `hooks.rs:34`, `:43`, `:97` |
| `SyncDispatch` / `AsyncDispatch`; `invoke` (globals bind `dispatch.rs:342`, adapter call `:377`, wrap `:390`); `invoke_async` (bind `:429`) | `dispatch.rs:44`, `:64`, `:317`, `:410` |

### Facade entry points

- `RootApplication` (`application.rs:306`): `run` `:337` →
  `execute_root_full`; `run_async` `:370`; `run_tokio` `:410`;
  `try_run_with_args` `:466` → `render_captured`.
- `CommandApplication` (`application.rs:509`): `run` `:537` →
  `execute_application_full`; `run_async` `:565`; `run_tokio` `:600`.
- Text pipeline (`text_output.rs`): `run_text_pipeline` `:244` is the
  single pipeline (declared `:239-243`); `write_process_result_full`
  `:257` (process streams); `render_captured` `:279` (in-process);
  `render_text` `:140` is the doc-hidden `__internal` entry and
  delegates to the same body — not a parallel path.

### Typed-value erasure points (06.08 risk)

1. Native invocation in the generated adapter body:
   `invoke_native`/`invoke_native_async`
   (`inputs.rs:707`/`inputs.rs:684`; `text_output.rs:42,55`) check
   the pre-handler `TypeId` whitelist `native_return_renderer`
   (`text_output.rs:66`) — only `()`, `String`, `ExitCode`, and
   `Result<_, CommandError>` of those (D27/D28) — and box the value. First
   type-erasure.
2. Adapter return: the generated adapter returns that
   `Box<dyn Any>` (`SyncAdapter`/`AsyncAdapter`,
   `execution.rs:57,72`); dispatch wraps it as
   `SyncOutcome::Returned` (`execution.rs:248`; `dispatch.rs:377,390`).
3. `normalize_native_return(Box<dyn Any>) -> CommandOutcome<String>`
   (`text_output.rs:33`).
4. `normalize_sync_outcome -> CommandOutcome<String>`
   (`text_output.rs:231`) — sole conversion site.
5. `render_text_with_secondary(CommandOutcome<String>, …)`
   (`text_output.rs:183`); everything typed is `String` by here.

Highest-risk signatures for 06.08, in order: (1)
`invoke_native[_async]` + the whitelist in the generated adapter,
(2) the adapter types, (3)
`normalize_sync_outcome` → `render_text_with_secondary`. Runner-up:
`GlobalFlags.bind -> Box<dyn Any>` + `take_globals` downcast.

## 4. Regression pin map

### Macro emission (generated call sites)

Harness `crates/coconsole-macros/tests/run-fixtures.py:16-75` builds
fixtures as downstream binaries with per-fixture alias coverage:
`consumer.rs` under `coconsole` and `renamed`, most others under
`renamed`, `descriptor.rs` under `renamed_facade` only
(`run-fixtures.py:81-96`) — not every fixture under every alias.
Fail
fixtures pin exact diagnostics `(message, line, span)`.
Pass: `consumer.rs` (all surfaces), `signature.rs`, `descriptor.rs`,
`descriptor-hooks.rs`, `hook-adapters.rs`, `command.rs`, `service.rs`,
`singleton.rs`, `service-visibility.rs`, `service-names.rs`,
`positionals.rs`, `flags.rs`, `help-text.rs`, `groups.rs`.
Fail: `invalid-signatures.rs`, `invalid-hooks.rs`,
`invalid-service.rs`, `invalid-singleton.rs`,
`invalid-activation.rs`, `command-options.rs`,
`positional-conflicts.rs`, `flag-conflicts.rs`, `invalid-help.rs`,
`group-conflicts.rs`, `handwritten-group.rs`,
`descriptor-collision.rs`, cfg-gated companions, and
`legacy-group-trait.rs`, which pins the **absence** of
`__internal::DerivedArgs` (`run-fixtures.py:265`). Probe crate:
`fixtures/probe/src/lib.rs` (`signature_probe:35`,
`descriptor_probe:90`).

### Integration tests (direct by-name `__internal` pins)

Verified by grep over `crates/coconsole/tests/` at recording time:

| Surface | Pinning tests |
| --- | --- |
| `execute_root[_async][_tokio]`, `execute_nested*`, `SyncOutcome`, `TokioFlavor` | `sync_execution.rs`, `async_execution.rs` (+`_regressions`), `handler_injection.rs`, `application_composition.rs`, `execution_context.rs`, `graceful_shutdown.rs`, `cooperative_cancellation.rs`, hook dispatch/regression/probe/tokio suites, `tokio_runtime*.rs`, `tokio_multithread.rs`, `fast_paths.rs`, `lifecycle_integration.rs`, `flag_rule_attributes.rs`, `optional_default_flags.rs`, `repeatable_value_flags*.rs` |
| `Parser`, `ParseOutcome` | `builtin_options.rs`, `global_options.rs`, `execution_context.rs`, `command_hierarchy.rs`, `clap_adapter.rs`, `fast_paths.rs`, `repeatable_value_flags*.rs`, `standalone_root.rs`, `after_hook_dispatch_probes.rs` |
| `normalize_native_return`, `render_text` | `text_output.rs:5-125` (direct import; newline-once, silent `()`/`ExitCode`, unsupported `17_u16`, secondary/status rules) |
| `root_descriptor` | `standalone_root.rs` |
| `project_global_options` | `global_options.rs` |
| `generated_invocation_context` | `execution_context.rs` |
| `validate_command_spellings` | `command_names.rs` |
| `prepare_value_flag`, `bind_value_flag`, `validate_flag_rules` | `flag_rules.rs` |
| Dispatch/globals binding phases | `dispatch/tests.rs` (`globals_binding_failure_*` `:234`,`:272`,`:322`; entry-point finalize `:455`; pre-cancelled `:609`,`:704`), `execution/tests.rs` |
| No emission (public paths) | `application_composition.rs`, `explicit_registration.rs`, `service_composition.rs`, `trait_bindings.rs` |

### Gaps closed by this spike

These ABI names had **no by-name regression test** (grep-verified);
`crates/coconsole/tests/internal_contract.rs` now pins each directly:

| Symbol | Pin |
| --- | --- |
| `invoke_native` | supported return boxes; unsupported rejected **before** the handler runs (D28 guard) |
| `invoke_native_async` | same, async path |
| `PreparedValueFlag` | type named; `bind` uses decoded default when absent, explicit value wins, repeat rejected |
| `CommandSpellingCollision` | type named; distinct declared names sharing one spelling pin `spelling`/`first`/`second` |
| `generated_globals` | signature construction pin only (fields are crate-private; pairing is covered by macro fixtures, not this pin) |
| `take_globals` | downcast success; `None` and wrong-type errors pinned |
| `missing_service_registry` | exact general-failure message pinned |
| `resolve_service_error` | message preserved; resolution error kept as `CommandError` source |

Residual note: symbols above were previously covered only indirectly
through generated adapters; the new pins name them so a rename or
signature change fails a focused test instead of surfacing as a
macro-expansion error in an unrelated fixture.

## 5. Spec anchors

- D38: `docs/designs/stage-06-console-results-and-errors.md:81-82`
  (typed preservation includes the Stage 05 signature inventory
  shared with 06.02), `:119-120` (`__internal` owned jointly by
  macros and facade, inventory-first migration), `:244` (shim
  without inventory rejected).
- D27: `:80` (`E` bound is `CommandError` only). D28: `:80-81`
  (compile-time plus runtime-guard rejection). D23: `:101-102`
  (redaction boundary in the 06.02 pipeline).
- Parent issues: 06.02 (#10, pipeline), 06.08 (#17, typed returns).

## 6. Update — machine-mode activation (#20, 2026-12-11)

Signature moves made under the D38 inventory rule above, in the same
change as their macro emission:

- `SyncAdapter`/`AsyncAdapter` gain a trailing `OutputMode` parameter
  (the resolved mode); generated `__invoke_sync`/`__invoke_async`
  bodies spell it inline and call the new
  `invoke_native_with_mode`/`invoke_native_async_with_mode` helpers,
  which reject a text-only return before the handler in machine mode.
  The previous `invoke_native`/`invoke_native_async` remain as
  `Text`-mode wrappers (pinned by `internal_contract.rs`).
- Crate-private `execute_*_full` executors gain one
  `Option<OutputMode>` per-call layer (`None` from existing entry
  points) and return the resolved mode as a third tuple element for
  the rendering stage; the plain doc-hidden `execute_root*` /
  `execute_nested*` signatures are unchanged.
- `SyncDispatch`/`AsyncDispatch` gain a resolved `output_mode` field.
- New `__internal` names: `OutputMode`,
  `invoke_native_with_mode`, `invoke_native_async_with_mode`,
  `normalize_command_output_preserved`, `MachineCapable` (the single
  guard authority: delegates to `CommandOutput::JSON_CAPABLE` for
  custom types, `true` for natives and `Result` thereof; the
  `invoke_*_with_mode` helpers bound it directly);
  `PreservedNative`
  gains the `Custom { text, json }` variant;
  `generated_registration` gains the per-registration
  `machine_disabled: Option<bool>` parameter; core `CommandMetadata`
  gains `machine_disabled` and the `JSON_FLAG_INPUT` descriptor.
- Pins: `machine_output` target (activation + truth table, both
  feature configurations), `internal_contract.rs`
  (`invoke_native_with_mode*`, `normalize_command_output_preserved`,
  `OutputMode` default), `machine-mode`/`invalid-machine-mode`
  macro fixtures.
- File splits for the code-analysis SLOC gate (no behavior change):
  inline test modules of `text_output.rs`/`application.rs` moved to
  `text_output/tests.rs`/`application/tests.rs` (the excluded
  `tests.rs` pattern dispatch/execution already used), the
  `CommandApplication` impl moved to `application/command.rs`, and
  the root executors plus `block_on_tokio` moved to
  `execution/root.rs` (re-exported from `execution.rs`).
