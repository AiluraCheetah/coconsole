# ADR-33: Configuration engine behind a stamped-source wrapper

## Status

Accepted. The selection below was proposed from the 07.01 evidence
in [experiment 07-01](../../experiments/07-01-config-provenance-spike/README.md)
(issue #97, [PR #98](https://github.com/ailuracollective/coconsole/pull/98))
and explicitly approved by the maintainer in review on 2026-12-13,
recorded through the [change process](change-process.md). The
normative text
([SPEC-18](../specifications/configuration.md#spec-18)) is revised in
this same change. This record supersedes only the pending loader
determination inside [ADR-18](ADR-18.md) ("Figment vs lightweight own
loader determined by equivalent POC/benchmarks"); ADR-18's TOML-only
persistent-format boundary carries forward unchanged, and ADR-18
remains Accepted for that boundary.

## Context

Stage 07 needs a loading/merging engine for the
[SPEC-19](../specifications/configuration.md#spec-19) effective
configuration: five precedence layers, recursive table merge, array
replacement, typed extraction, and the source-level provenance of
07.13 (`source_of`, redacted `explain`). [ADR-18](ADR-18.md) and
[SPEC-18](../specifications/configuration.md#spec-18) left the
engine open. The Stage 07 plan closes the candidate set at 07.01
start: `config` (config-rs) as the selected direction, with a
lightweight own merger as fallback; `figment` was excluded from
evaluation by the maturity filter (0.10 line, no release since
2024-05). Substage 07.01 requires, in order, a timeboxed provenance
spike in `config` (does its public surface expose origin by path,
and what wrapper does it need?) and then verification against
SPEC-19 conformance fixtures over real files, larger and
heterogeneous shapes, dotted keys, environment mapping, merge and
array-replacement semantics, and provenance expectations, with the
repeated-run median benchmark method of experiment 01-11 extended
to real files. Both phases are recorded in experiment
[07-01](../../experiments/07-01-config-provenance-spike/README.md).

## Decision

Select `config` 0.15.27 (`default-features = false`, `toml` feature
only; declared `rust-version` 1.88.0, MIT OR Apache-2.0) as the
loading/merging engine, behind a wrapper owned by the configuration
crate. The wrapper, not the engine's convenience APIs, owns:

1. **Layer stamping.** Each layer enters the engine as a custom
   source whose values carry the layer name as origin. `Map` is not
   a source in 0.15.27, and `set_default`, `set_override`,
   `File::from_str`, and `Config::try_from` stamp nothing, so none
   of them may carry a provenance layer. Real files are read and
   stamped by the wrapper (the 07.04 adapter contract shape); the
   built-in `File::with_name` alternative was also fixture-proven
   with canonical-path mapping, but is not the proposed shape.
2. **Leaf-level provenance.** Table nodes carry no origin after a
   merge. `source_of` is defined for leaves; a table path reports
   mixed/unknown or the set of leaf origins, never one layer.
3. **Redacted diagnostics.** Upstream error text is never forwarded:
   typed-extraction errors quote the offending value and TOML parse
   errors quote the offending line, both observed leaking sentinel
   secrets. The configuration layer rebuilds diagnostics as source,
   field, and expected type (07.12/07.13).
4. **Key canonicalization.** The merge setter splits quoted dotted
   keys into nested paths and cache lookup is case-sensitive, so
   case and dotted-key handling are wrapper duties against the
   canonical declared field path (07.04).
5. **Environment injection.** The built-in `Environment` source
   stamps one constant origin, defaults its prefix separator to the
   separator, and silently skips non-UTF-8 keys — all diverging
   from 07.08/07.09. The wrapper feeds an injected snapshot
   (07.08) through the stamped source instead.
6. **Datetime limitation.** TOML datetimes extract as strings; there
   is no datetime kind. Typed date/time fields stay out of scope
   until a consumer need is demonstrated.
7. **Uniform typed retrieval.** Every typed read goes through one
   generic on the loaded snapshot type: `config.get::<T>()` with
   no path assumes the root, and `config.get_at::<T>(path)`
   searches the given string as-is — scalars, collections, and
   subtrees alike (Rust has no optional arguments, so root and
   explicit-path are the two uniform forms). The engine's per-type
   getters (`get_string`, `get_int`, `get_table`, ...) are not
   exposed, and its inherent `get` is not reused: an extension
   trait cannot shadow it (probe-verified), and its error type
   quotes offending values. Raw values with their origin travel
   through `config.value_at(path)`, and `config.source_of(path)`
   answers provenance alone. Typed errors are rebuilt redacted
   (path, expected type, and the leaf origin when the located
   node is a leaf).
8. **Builder and singleton handle.** A composition-time builder,
   assembled by the framework from the declaration metadata and
   consumed by `build()`, loads eagerly and produces exactly one
   `LoadedConfig` handle per composed application, registered as
   a singleton (`Arc<LoadedConfig>` injection per SPEC-09) — not
   a process-global static, and not transient per resolution. The
   handle owns the current snapshot behind a lock plus the
   retained layer recipes, so `reload()` re-reads through the
   same adapters and swaps atomically, keeping the previous
   snapshot on failure. Load failures cross the boundary as a
   redacted `LoadError` (layer, file, line/column at most), never
   as upstream error text.

Merge precedence, recursive table merge, array replacement
(including arrays of tables), and type replacement all passed the
SPEC-19 conformance fixtures, which use small inline documents by
design; the 33,425-byte defaults layer plus four partial layers
is benchmark-only (see the benchmark evidence below).
Merged-effective validation semantics also passed: a mistyped
lower-layer value overridden validly above does not abort the
load.

## Rationale

Evidence distinguishes the candidates on the plan's recorded
criteria, weighted in this order:

| Criterion | Weight | Evidence |
| --- | --- | --- |
| SPEC-19 correctness (gate) | Must pass | `config` passes every fixture behavior; the fixtures pin the engine deviations behind duties 2, 3, 5, and 6, while duty 4 (key canonicalization) is wrapper-side behavior with no verifying fixture yet; duties 7 and 8 are pinned by the retrieval and reload tests |
| Provenance capability (gate) | Must pass | Leaf origins exact under the stamped wrapper; unattainable through built-in conveniences |
| Maintenance burden | High | Engine owns merge/deserialize correctness; wrapper is the stamped source plus diagnostic rebuilding, both already planned crate responsibilities (07.04, 07.12) |
| Size / startup / memory | Measured, no budget yet | One noisy run: stamped config 811,696 B stripped (+24.6% vs lightweight), loop 855.7 ms/500 loads vs builtin 769.5 ms and lightweight 531.8 ms; peak RSS 4,980 KiB vs 4,220 KiB. Numeric budgets belong to ADR-25 substages in Stage 11 |

The lightweight merger was fastest and smallest in both 01-11 and
the phase-2 benchmark, but it carries the merge, type-replacement,
and provenance correctness burden itself (01-11 README). Its
provenance is native (no stamping needed), which keeps it a
credible fallback if a later fixture shape or an ADR-25 budget
fails `config` behind the wrapper.

## Alternatives

- **Lightweight own merger over `toml` values** (fallback). Passed
  the 01-11 prototype contract and is smaller and faster, but owns
  all merge/provenance correctness. Retained, not selected.
- **`figment`** (excluded before evaluation). Passed the 01-11
  prototype contract, but the maturity filter excludes the 0.10
  line (no release since 2024-05); not re-evaluated.
- **Built-in `config` sources without a wrapper.** Rejected by
  evidence: provenance is `None` on every winning leaf, origins are
  cwd-relative paths or one environment constant, and error text
  leaks values.

## Consequences

- On acceptance: revise SPEC-18 to record the selection; mark
  ADR-18 superseded in its loader-determination part only; unblock
  the ADR-18-gated substages (07.04, 07.11, 07.13). Dependencies
  still land with the implementing substage (07.04), never ahead.
- Duty 1 (stamping), duty 4 (canonical keys), duty 5
  (environment injection), and duty 6 (datetime handling) become
  acceptance criteria for 07.04; duty 3 (diagnostics, with the
  retrieval errors of duty 7) for 07.12; duty 2 (leaf-level
  provenance) for 07.13; and duties 7 and 8 (uniform retrieval,
  builder and singleton handle) for 07.04/07.22. The phase-2
  fixtures seed the conformance suite, except duty 4, which has
  no verifying wrapper fixture yet.
- If a later larger-shape fixture or an ADR-25 numeric budget
  fails, the lightweight fallback decision reopens under the same
  change process.

## References

- [ADR-18](ADR-18.md) (loader determination this would supersede in
  part), [SPEC-18](../specifications/configuration.md#spec-18),
  [SPEC-19](../specifications/configuration.md#spec-19)
- [Stage 07 plan](../../plan/07-configuration-and-environment.md)
  (07.01, 07.04, 07.11–07.13) and
  [POC-07](../specifications/open-evidence.md#poc-07)
- Experiments 01-11 (lightweight vs figment) and
  [07-01](../../experiments/07-01-config-provenance-spike/README.md)

## Evidence

- [07-01 README](../../experiments/07-01-config-provenance-spike/README.md):
  phase-1 provenance probe (findings 1–12) and phase-2 SPEC-19
  fixture results over real files, including the two intentional
  leak controls; raw outputs in `probe-results.txt`.
- Consumer review (phase 3 in the same README): `ucache` at
  `7bea95a`, a real coconsole consumer with a hand-rolled loader,
  surfaces consumer needs the duties must still answer: per-field
  merge policy, presence-separate overrides, opt-in strict
  unknown-field rejection, and document-level access for
  selection and version gating. Its `exclude` append case openly
  conflicts with SPEC-19 array replacement and is not resolved by
  duties 1–8. The review validates the loader-isolation seam (one
  TOML-knowing loader feeding a resolved struct), not the
  individual duties.
- [07-01 benchmark](../../experiments/07-01-config-provenance-spike/benchmark-results.txt):
  one noisy median run on Linux x86_64 (Rust 1.100.1), 33,425-byte
  defaults layer, values in the Rationale table. One run supports
  exploration, not a budget.
- Unverified: non-UTF-8 environment handling by execution (read
  from the 0.15.27 source), MSRV 1.91 build, non-Linux platforms,
  `config` features beyond `toml`, and provenance overhead at
  larger shapes. No explicit review approval exists yet; this
  proposal is not approved by the evidence alone.
