# 07.01: config-rs provenance spike + SPEC-19 verification (phases 1–2)

Timeboxed provenance spike (phase 1) and SPEC-19 verification
(phase 2) preceding the ADR-18 verification record for substage
07.01 in the
[Stage 07 plan](../../plan/07-configuration-and-environment.md#substages).
It feeds [POC-07](../../docs/specifications/open-evidence.md#poc-07)
and the [SPEC-19](../../docs/specifications/configuration.md#spec-19)
effective-configuration contract. No GitHub issue number exists yet
for 07.01 (see the plan traceability table), and this spike does not
change the production workspace or select a configuration engine.

## Question and method

Does the public surface of `config` (config-rs) 0.15.27 expose the
winning source per key path after a layered merge, and what wrapper
does a consumer need to obtain the source-level provenance that
07.13 requires (`source_of`, redacted `explain`)?

The fixture is the same five layers as experiment 01-11
(defaults < user < project < environment < overrides; token is a
secret-classified sentinel). The probe binary builds the fixture
through several constructions and prints origins and kinds per path,
never secret values:

- A: each layer stamped with its layer name through a custom
  `config::Source` (`StampedSource` in `src/lib.rs`).
- B (control): built-in conveniences only — `set_default`,
  `File::from_str`, `set_override`.
- C/C2: built-in `Environment` source over real process variables
  set by the probe binary itself, including an empty value.
- D (control): `Config::try_from` of a typed struct.
- E/E2: cumulative snapshot-diff attribution (the 07.11 sketch),
  including an intentional control where the override repeats the
  project value.
- F: type replacement in both directions.
- G: flat dotted key with written case through a `Map`.
- H: TOML datetime through the built-in and stamped paths.
- I: real file through `File::with_name`.

## Reproduce

From this directory, with the repository pinned toolchain
(Rust 1.100.1) on Linux x86_64:

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked
python3 benchmark.py
```

Dependencies are locked in this directory's `Cargo.lock`: `config`
0.15.27 with default features off and only the `toml` feature (its
declared `rust-version` is 1.88.0, at most the workspace MSRV 1.91;
license MIT OR Apache-2.0), `toml` 1.2.3+spec-1.1.0 (the workspace
locked line the plan requires retesting), and
`serde` 1.0.230. The raw probe output is in
[probe-results.txt](probe-results.txt); provenance paths in section
I are relative to the working directory, so that section's origin
strings vary with where the probe runs.

## Observed results

### Stamped layers preserve leaf origins (A)

| Path | Winning origin | Typed value kind |
| --- | --- | --- |
| `server.host` | `environment` | string |
| `server.token` | `environment` | string (redacted in probe) |
| `server.port` | `overrides` | integer 9000 |
| `server.workers` | `project` | integer 4 |
| `tags` | `project` | array replaced, not concatenated |

These are exactly the 01-11 expectations, now read back through the
public `Config.cache` tree and `Value::origin()` per node.

### Findings

1. **No origin-by-path method exists on `Config`.** The documented
   0.15.27 surface is `get*`, `try_deserialize`, `builder`, and
   `try_from`, plus the public `cache: Value` field. The only public
   route to provenance is walking `cache` and calling
   `Value::origin()` at each node.
2. **Leaf origins survive the merge when stamped up front.**
   Scalars and arrays carry the winning layer; array elements are
   stamped individually. Type replacement drops stale child origins
   in both directions (F1/F2).
3. **Table nodes carry no origin after a merge.** Intermediate
   tables are created origin-less by the setter and later merges do
   not restamp them, so `server` reads `None` even though its leaves
   name three different layers. Provenance is therefore leaf-level:
   `source_of` on a table path has no single answer and must report
   mixed/unknown (or the set of leaf origins), never one layer.
4. **`Map<String, Value>` is not a `config` source in 0.15.27.**
   Adding one fails to compile; the implementing types are `Config`,
   `Environment`, `File`, and `Vec` sources. The tested wrapper is a
   small custom `Source` whose `collect` returns the stamped map;
   the crate's default `collect_to` then merges each top-level entry
   while preserving per-value origins.
5. **Built-in conveniences stamp nothing (control B).** Leaves
   winning from `set_default`, `File::from_str`, and `set_override`
   all read `None`, as does every leaf of a `Config::try_from`
   struct (control D). An integration built on those APIs cannot
   provide 07.13 provenance.
6. **Built-in file origins are raw paths.** `File::with_name`
   stamps a cwd-relative path (section I), which changes with the
   working directory; a wrapper must map canonical file paths to
   layers itself rather than compare origin strings.
7. **Environment stamps one constant.** Every variable reads
   `"the environment"` (C), indistinguishable across two different
   `Environment` sources. An empty value is present as an empty
   string (C2), and `try_parsing(true)` coerces `"9000"` to an
   integer. Gotcha observed while probing: with only `separator`
   set, the prefix separator defaults to the separator, so
   `COCO_SPK_SERVER__HOST` matched nothing until
   `prefix_separator("_")` was set explicitly. Non-UTF-8 environment
   keys are a source-read observation, not a run one: the 0.15.27
   collector silently skips them, which diverges from the 07.08
   redacted-load-error contract and belongs to the fixture phase.
8. **Keys keep their written case.** A flat `Server.Host` map key
   splits into nested `Server.Host` (G), but lookup stays
   case-sensitive, so layers disagreeing on case would create
   parallel keys. Canonical-case enforcement is wrapper duty.
9. **TOML datetimes become strings on both paths (H).** The
   built-in TOML source and the stamped conversion both yield
   `String("2026-01-01T00:00:00Z")`; there is no datetime kind.
10. **Snapshot diff agrees on the fixture but is blind to equal
    values (E, intentional control E2).** When the override repeats
    the project's port (8100), diff attributes `server.port` to
    `project` while stamped origins correctly say `overrides`.
    Diff attribution can only be a fallback.
11. **Origins never contain values.** Stamped origins are layer
    names; file origins are paths; environment origin is a constant.
    That makes origin strings safe to show, but 07.13 `explain`
    must still never print the value beside them.
12. **An extension trait cannot own `get`.** A temporary compile
    probe defined a trait `get` returning a private error type
    for `config::Config`; the call resolved to the inherent
    engine `get` and failed with E0308 (expected
    `Result<i64, MineError>`, found `Result<_, ConfigError>`),
    captured in `probe-results.txt` section K. Method resolution
    therefore forces the snapshot type to own `get` (ADR-33 duty
    7); `spec19_engine_inherent_get_resolution_pin` pins the
    inherent signature.

## Phase 2: SPEC-19 fixtures over real files

`tests/spec19_fixtures.rs` (13 tests) verifies the SPEC-19
behaviors over real files on disk: precedence across the five
layers, recursive table merge, array and array-of-tables
replacement, provenance through both the stamped wrapper and
built-in `File::with_name` paths mapped back by canonical path,
merged-effective validation (a mistyped lower layer overridden
validly above still loads), environment mapping with the built-in
source (prefix, `__` separator, `try_parsing` coercion, empty
value present, explicit override still wins), dotted and quoted
keys, unknown fields, datetime-to-string extraction, empty
containers, and scalar/table type replacement.

Two intentional controls pin divergences a wrapper must correct:

- Typed-extraction error text quotes the offending value verbatim
  (`invalid type: string "sentinel-secret-port", expected an
  integer for key 'server.port' in overrides`).
- A TOML syntax error quotes the offending line, including when
  the secret itself sits on that line.

Raw upstream error display is therefore not redaction-safe in
either shape; the configuration layer must rebuild diagnostics
(07.12). The built-in environment source also diverges from
07.08/07.09 (constant origin, silent non-UTF-8 skip read from
source), so the proposed shape injects a snapshot through the
stamped source instead.

The benchmark (`benchmark.py`, method adapted from 01-11; raw
output in [benchmark-results.txt](benchmark-results.txt)) loads a
33,425-byte defaults file plus four partial layers. One noisy run
on Linux x86_64, Rust 1.100.1:

| Variant | Stripped (B) | One load, median of 30 (ms) | 500 loads, median of 5 (ms) | Peak RSS (KiB) |
| --- | ---: | ---: | ---: | ---: |
| Lightweight | 651,256 | 3.111 | 531.784 | 4,220 |
| config-stamped | 811,696 | 4.036 | 855.731 | 4,980 |
| config-builtin | 811,696 | 3.683 | 769.514 | 4,644 |

The stamped wrapper costs about 11% over the built-in shape in the
loop median and the engine costs about 25% stripped size over the
lightweight merger; no numeric budget exists yet (ADR-25 owns
them in Stage 11), so these are recorded costs, not pass/fail
thresholds.

## Consumer point of view: ucache (phase 3, review only)

`ailuracollective/ucache` at `7bea95a` is a real coconsole
consumer; its manifest notes that `coconsole-config` is only a
scaffold, so it hand-rolls its loader in `src/support/config.rs`
(495 lines) on `toml` + `serde`. Read-only review findings:

- The swap seam already exists: one `load(config_flag,
  &Overrides) -> ResolvedConfig`, with the loader as the only
  TOML-knowing module and commands/backends consuming the resolved
  struct. That is the shape a native loader must fit to replace it
  without touching callers.
- Implemented layering is defaults < file < environment detection
  (backend choice only) < CLI overrides. There is no provenance
  query except one manual `backend_explicit` bit, consumed by a
  safety guard — a narrow, real use of origin metadata.
- Merge policy is per-field and hand-written: scalars replace,
  `files`/`paths` replace when the override is non-empty, and
  `exclude` appends. SPEC-19 array replacement would break the
  append case, so the interface needs a per-field policy or a
  consumer post-merge step.
- Presence uses sentinels (`Option` scalars, empty `Vec` = not
  provided, documented in the source as a limitation), which is
  exactly the gap 07.10 presence-separate overrides fill.
- Unknown fields are rejected loudly and `version = 1` is
  required; errors name the file and field with a remediation
  hint, but forward raw `toml` error text — the leak pattern the
  phase-2 controls pin. Strict mode (07.02 opt-in) has a real
  consumer.
- Named `[[cache]]` selection and version gating are consumer
  policy over the document, so the loader must expose
  document-level navigation, not only a flattened typed root.
- Structural validation happens at load; per-operation needs are
  deferred (`require_files`/`require_paths` at call sites),
  matching the syntax/type/semantics phase split.

## What remains unverified or out of scope

- Wider ADR-18 shapes beyond the phase-2 fixtures: larger and
  still more heterogeneous documents, comprehensive dotted-key and
  environment-mapping tables (07.09), the `--config` single-file
  rule (07.06/07.07), and provenance cost at larger shapes.
- Numeric budgets: the phase-2 benchmark is one noisy run; budgets
  belong to ADR-25 substages in Stage 11.
- An MSRV 1.91 build (only the declared `rust-version` 1.88.0 was
  checked; runs used the pinned 1.100.1 toolchain), non-Linux
  platforms, and `config` features beyond `toml`.
- Non-UTF-8 environment handling by execution (finding 7 is read
  from the 0.15.27 source), and per-type env coercion tables (07.09).

## Implication and decision state

The gating question of 07.01 phase 1 is answered: origin by path is
reachable through the public surface, at leaf level only, and only
behind a wrapper that stamps each layer through a custom source.
Phase 2 verifies the merge semantics over real files and prices
the wrapper. The selection proposed from this evidence —
`config` 0.15.27 behind duties 1–8, lightweight merger retained
as fallback — is recorded in
[ADR-33](../../docs/decisions/ADR-33.md) (Proposed). No engine is
selected by this experiment: ADR-33 changes nothing until the
maintainer approves it in review under the change process, and
ADR-18 and SPEC-18 stay in force until then. This record feeds
[POC-07](../../docs/specifications/open-evidence.md#poc-07).
