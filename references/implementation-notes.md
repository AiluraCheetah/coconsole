# Implementation research notes

Non-normative technical ideas preserved from the design discussion. These notes must not be mistaken for final APIs.

## Generated adapters for heterogeneous functions

Rust stable does not provide general variadic generics. Axum-like Handler<Params> tuple implementations and macro-generated arity ladders are one approach; Dptree and Bevy provide related precedents. Coconsole selected a specialized adapter per annotated function instead. The attribute macro inspects syntax (not arbitrary type-system reflection), strips helper parameter attributes, preserves the original function and emits metadata, dependency declarations and invocation glue. Syn/Quote/proc-macro2 are candidates. Use span-aware diagnostics and compile-fail tests.

Conceptual expansion of #[command] fn build(#[flag] release: bool, builder: BuildService) -> Result<()>:

~~~rust
fn invoke(ctx: CommandContext) -> CommandResult {
    let release = ctx.flag::<bool>("release")?;
    let builder = ctx.resolve::<BuildService>()?;
    normalize(build(release, builder))
}
~~~

The registry stores homogeneous descriptors containing metadata and erased invokers; the original parameter types remain intact within each generated adapter. Use separate sync and async invokers. A boxed future is a candidate only on async paths. Avoid forcing futures or heap allocation into ordinary sync execution. A descriptor could use static string/slice references with dynamic metadata only where necessary. Generated companion modules (build::COMMAND) are the chosen public shape; investigate namespaces, collisions, cfg, visibility and renamed dependency paths. Replacing the function with a descriptor or requiring command!(build) was considered and not selected.

A procedural macro cannot inspect the complete type system or automatically traverse all external modules. Explicit descriptor composition removes filesystem discovery and runtime reflection. Static metadata and typed validation move work to compile time, but parser construction still has runtime cost. Hidden technical API may be needed for generated cross-crate code; it is not a supported manual alternative.

## Dependency storage and cancellation

TypeId/Any-based erased factory storage, Arc for shared ownership and OnceCell-like initialization were investigated. Type erasure is a storage technique, not a public Bag. Distinguish transient values, shared concrete services and dyn-compatible trait handles. A singleton state machine could distinguish uninitialized, initializing, ready and failed/reset states. A failed or cancelled attempt must allow later retry. Detect cycles before waiting on a cell, including concurrent cross-task cycles; a simple recursion stack alone is insufficient for all concurrent cases. Do not hold a registry lock while invoking arbitrary constructors. Exact algorithm and waiter semantics are POC work.

## Output and metadata

Avoid overlapping blanket trait implementations (e.g. every Serialize plus Result<T,E>); use explicit output contracts and generated adapters. No mandatory Serialize or Display for human-only output. Runtime JSON feature should not leak mandatory serialization dependencies into minimal apps. Check output completion and finalization ordering to avoid emitting success before a fatal cleanup failure. Structured errors from parsing need the same contract as errors from handlers.

## Resource budgets and build profiles

Lazy construction reduces startup and memory but does not necessarily reduce linked code size. Feature gating removes unused capabilities; dead-code elimination, LTO and stripping may reduce final executable size. Measure under documented equivalent release profiles and toolchains; avoid artificially favorable baselines. Macro dependencies primarily affect build costs. Cargo feature unification can enable dependencies indirectly. Inspect dependency trees and verify sync-only, default, JSON-disabled, async, config and full feature combinations independently.

Do not optimize away safety or idiomatic Rust. Prefer safe ownership, RAII, ordinary Result errors and small interfaces. Use no unsafe in own code unless unavoidable and specifically justified/reviewed. Avoid blanket Send/Sync/'static bounds on components that do not need them. Do not make unsupported claims about zero overhead.

## Configuration considerations

Loader combines sources; store edits only the selected persisted TOML layer. Keep value provenance to explain effective configuration without leaking secrets. Atomic replace alone does not prevent lost read-modify-write updates; hold an appropriate cross-process lock over the complete transaction. Verify platform-specific file replacement and permissions. Preserve comments and unknown fields via document-level editing rather than wholesale serialization where necessary. Invalid files must not be overwritten. No mutation of global process environment for dotenv or tests.

## Historical alternative designs

The route-like console.rs and function attributes are complementary: generated metadata describes each command while explicit composition controls effective names/groups. A filesystem router, Nest-style module system and auto-discovery via inventory/linkme were considered but deferred or rejected as default. Root command reuses the command infrastructure instead of a separate application macro. Initial hook semantics replace a full Next/middleware pipeline. Services are constructor functions rather than annotated fields; singleton and transient cover MVP, scoped waits for demand. Public manual registration of arbitrary factories was superseded by the declarative-only decision.

No dependency on Laravel, Axum, Bevy, Dptree, Tower or other reference frameworks follows from studying these patterns.
