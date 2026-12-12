# Stage 03 implementation audit

Audit [#109](https://github.com/ailuracollective/coconsole/issues/109).
Reviewed [main at `f70c79e`](https://github.com/ailuracollective/coconsole/tree/f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4),
after the executable facade (#62), synchronous executor (#111), and text
renderer (#112) merged. Linux x86_64, Rust 1.100.1.

The minimal executable gate passes: both downstream applications compile and
run with declared arguments, scoped help, version, and verified process
streams/status. It does not establish full public coverage of naming or globals.
Keep [the Stage 03 milestone](https://github.com/ailuracollective/coconsole/milestone/4)
open until the public integration gaps are resolved or explicitly deferred.
Treat the return-side-effect defect as a pre-alpha blocker; correct the
copy/paste examples and install the diagnostic fixture gate before calling the
developer experience verified. This audit makes no production changes.

## Traceability

| Slice | What was verified | Verdict |
| --- | --- | --- |
| 03.01 | Renamed facade, hidden contracts, error spans; `consumer.rs` and `unsupported.rs` macro cases. | Aligned |
| 03.02 | A normal callable function survives `#[command]`; generated companion only, unregistered functions excluded. `command.rs`, `explicit_registration.rs`. | Aligned |
| 03.03 | Typed sync/async descriptors preserve relative paths and handler identity. `descriptor.rs` macro fixture. | Aligned |
| 03.04 | Signature classifies positional, named, grouped and injected parameters; invalid signatures have source-span checks. `signature.rs`, `invalid-signatures.rs`. | Aligned |
| 03.05 | Required positionals use typed conversion; missing/invalid/excess data report usage. `positionals.rs`, `clap_adapter.rs`, `executable_facade.rs`. | Aligned |
| 03.06 | Primitive bool switch and explicit single-character shorts work; value options bind through the facade. `flags.rs`, `flag-conflicts.rs`, `clap_adapter.rs`. | Aligned |
| 03.07 | Derived groups bind leaf fields, with no supported handwritten extension. `groups.rs`, `group-conflicts.rs`, `handwritten-group.rs`, `legacy-group-trait.rs`. | Aligned |
| 03.08 | Definitions, contradictions, explicit occurrences and typed defaults are verified at the binding boundary. The public attribute grammar for defaults/relations is still deferred; the executable false switch default is not evidence of authored defaults. `flag_rules.rs`, `clap_adapter.rs`. | Approved/deferred |
| 03.09 | Core precedence/aliases work in `command_names.rs`; public annotation and registration still cannot express them. [#117](https://github.com/ailuracollective/coconsole/issues/117). | Deviation at facade |
| 03.10 | Public registration accepts the generated nominal companion and freezes the set. `explicit_registration.rs` and compile-fail Rustdoc. | Aligned |
| 03.11 | Canonical paths and sibling collisions checked at each scope; nested build/deploy and scoped reuse covered by `command_hierarchy.rs`. | Aligned |
| 03.12 | The root needs no synthetic route or `console.rs`; hierarchy cannot attach to an already selected root. `standalone_root.rs`, executable tests and Rustdoc. | Aligned |
| 03.13 | Globals work via technical metadata in `global_options.rs` and `clap_adapter.rs`, including repeated-input rejection; the public runner cannot opt into them. [#118](https://github.com/ailuracollective/coconsole/issues/118). | Deviation at facade |
| 03.14 | Clap lives in the facade, validates metadata and emits normalized explicit inputs. Invalid invocation is usage; `clap_adapter.rs`. | Aligned for implemented grammar |
| 03.15 | Scoped help, hierarchical `help`, root version, collisions, and no JSON advertisement in either feature mode; `builtin_options.rs`. | Aligned |
| 03.16 | Exact negative spans and supported cfg/re-exports/aliases/visibility pass locally. The hosted quality workflow does not execute this harness. [#120](https://github.com/ailuracollective/coconsole/issues/120). | Aligned locally; CI protection missing |
| 03.17 | Both real subprocess fixtures assert stdout/stderr/status, help, version, and boolean default with no Tokio/JSON dependency. An unsupported return is only diagnosed after execution. [#119](https://github.com/ailuracollective/coconsole/issues/119). | Gate met; behavior defect found |
| 03.18 | Separate benchmark [#90](https://github.com/ailuracollective/coconsole/issues/90), [PR #116](https://github.com/ailuracollective/coconsole/pull/116). It documents paired measurements and does not apply the experimental patch. No production delta to re-audit if that remains its scope. | Evidence separate |

## Prioritized findings

1. **High — unsupported return executes first ([#119](https://github.com/ailuracollective/coconsole/issues/119)).**
   The selected adapter runs at [execution.rs:78–92](https://github.com/ailuracollective/coconsole/blob/f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4/crates/coconsole/src/execution.rs#L78-L92).
   The unsupported native-return error is decided only from the boxed result at
   [text_output.rs:19–29](https://github.com/ailuracollective/coconsole/blob/f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4/crates/coconsole/src/text_output.rs#L19-L29).
   A probe printed `handler ran` on stdout, then reported unsupported handler
   return on stderr and exited 1. Validate the selected executable adapter's
   return eligibility before allowing side effects, retaining supported aliases
   and no-execution display paths. This is a discovered runtime behavior, not
   a claim that the previous spec already mandated where to reject unsupported
   output.
2. **Medium — naming contract is stranded in core ([#117](https://github.com/ailuracollective/coconsole/issues/117)).**
   [SPEC-03](../specifications/commands.md#spec-03) describes effective precedence.
   The input `#[command(name = "deploy")]` yields “command attribute options
   are not supported yet”; calling `COMMAND.name("ship").alias("s")` yields
   E0599 on `name`. The macro supplies an inferred identity and empty aliases
   in [command.rs](../../crates/coconsole-macros/src/command/mod.rs) while
   `CommandMetadata::resolve_names` is exercised only by technical tests
   in this workspace. Approve one public declaration syntax and wire the
   existing validation, not a separate builder or public manual registration.
3. **Medium — no public declaration path for globals ([#118](https://github.com/ailuracollective/coconsole/issues/118)).**
   The technical path has real placement/collision coverage. However,
   [CommandApplication::run](https://github.com/ailuracollective/coconsole/blob/f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4/crates/coconsole/src/application.rs#L108-L117)
   passes a literal empty global slice, and `Application` has no declarative
   source for it. The sample application therefore cannot exercise the
   accepted global behavior. Connect a single approved declarative source;
   preserve explicit-only values and reject repeated globals across spellings.
4. **Medium — macro diagnostic checks are local only ([#120](https://github.com/ailuracollective/coconsole/issues/120)).**
   The [Rust quality job](https://github.com/ailuracollective/coconsole/blob/f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4/.github/workflows/rust-ci.yml#L30-L39)
   runs Python architecture fixtures, not `run-fixtures.py`; the matrix calls
   Cargo workspace/minimal tests. The exact span fixture is therefore absent
   from the hosted gate even though listed in SPEC-06. Run it from the pinned
   Linux quality job with locked fetch; do not weaken the expected spans.
5. **Low — runnable and illustrative syntax are mixed ([#121](https://github.com/ailuracollective/coconsole/issues/121)).**
   [The argument example](https://github.com/ailuracollective/coconsole/blob/f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4/references/api-examples.md#L74-L105)
   combines working grouped inputs with `#[flag(short)]`, `default = 4`,
   proposed services, and an alias invocation. Compiling the two exact flag
   forms produces “use an explicit short option” and “only 'short' is
   supported”. Keep current copy/paste examples compile-verified and separate
   from proposals. No language or API change is needed for this correction.

## Duplication, smells, and reachability

- **Verified duplication in the one-shot path, not a measured bottleneck.**
  [execution.rs:67–75](https://github.com/ailuracollective/coconsole/blob/f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4/crates/coconsole/src/execution.rs#L67-L75)
  takes ownership of the parser and uses it once; [Parser::parse](https://github.com/ailuracollective/coconsole/blob/f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4/crates/coconsole/src/parser.rs#L84-L103)
  clones the whole Clap builder for repeatable borrowed parsing. If profiling
  justifies it, consume the builder on the owned path without changing
  parser behavior. Do not attribute #90's compile time to this runtime clone.
- **Two representations, one validation contract.** The global projection
  validates the tree, but its read-only `for_path` view is fixture-only; the
  adapter constructs its own per-node copy from the same metadata. Current
  tests agree. When integrating globals, evaluate whether the two views can
  share more without losing per-level occurrences (#118). This is a
  maintainability risk, not a reproduced scope leak.
- **No confirmed dead production code.** `bind_value_flag` and
  `prepare_value_flag` appear only in their hidden exports and test/binding
  helpers, and `resolve_names` is not reached by the supported application API.
  The direct caller search plus default/minimal runs verify present use and
  absence of some production consumers, not removal safety. These are
  exercised contracts for deferred grammar, not deletion candidates.
  The JSON feature is a documented marker with no advertised option. No
  alternate supported manual registration surfaced: direct construction and
  the old `DerivedArgs` route still fail. Hidden macro glue is intentionally
  public for downstream expansion, not a supported extension API.

## Verification on the pinned revision

All commands below passed locally. This audit did not rerun every test on
Windows/macOS; the executable facade PR's recorded Rust matrix covered those
platforms. The minimal dependency listing contained neither Tokio nor
`serde_json`.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo check --workspace --locked
cargo test --workspace --locked
cargo check -p coconsole --no-default-features --locked
cargo test -p coconsole --no-default-features --locked
python3 -m unittest discover -s scripts -p 'test_*.py'
python3 scripts/check_architecture.py
cargo fetch --locked
python3 crates/coconsole-macros/tests/run-fixtures.py
cargo tree -p coconsole --no-default-features -e normal,build --locked
git diff --check
```

The suite retained #102's compile-fail checks for handwritten lookalikes and
the retired group trait, and #98's tests for malformed defaults (including when
an explicit value is present) and contradictory rules. Neither prior defect
reappeared under the tested contract.

To reproduce finding #119 in an isolated downstream package, depend on this
checkout with `default-features = false` and use:

```rust
use coconsole::{Application, command};

#[command]
fn test_command() -> u64 {
    println!("handler ran");
    7
}

fn main() -> std::process::ExitCode {
    Application::new("probe").root(test_command::COMMAND).unwrap().run()
}
```

Run `cargo run --quiet --bin unsupported_return >stdout.log 2>stderr.log`
with this code in `src/bin/unsupported_return.rs`; at the audited revision
stdout is nonempty and status is 1. Compile the exact linked annotation/flag
forms in separate downstream bins with `cargo check --bin naming` or
`cargo check --bin documented_flags` to reproduce findings #117 and #121.
