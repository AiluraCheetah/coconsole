# Experiments — index

Prototypes and proofs of concept live here, isolated from the production
workspace: each directory is its own crate with its own `Cargo.toml` /
`Cargo.lock` and is **not** a workspace member (see `../Cargo.toml`).
Evidence here is not production code and not a license to change the
specification; an unverified case stays unverified even when a fixture
is green.

This file is a discoverability index. It is not a status tracker for
production work — per-entry evidence and decision state live in the
[open-evidence register](../docs/specifications/open-evidence.md), and
Stage 01 consolidation lives in
[01.16](01-16-evidence-index/README.md).

| Experiment | Issue / stage | Feeds |
| --- | --- | --- |
| [01-01 Macro hygiene](01-01-macro-hygiene/README.md) | #23 | POC-01 |
| [01-02 Command descriptors](01-02-command-descriptors/README.md) | #24 | POC-01 |
| [01-03 Heterogeneous parameters](01-03-heterogeneous-parameters/README.md) | #25 | POC-01 |
| [01-04 Clap hierarchy](01-04-clap-hierarchy/README.md) | #26 | POC-01 |
| [01-05 DI ownership](01-05-di-ownership/README.md) | #27 | POC-02 |
| [01-06 DI concurrent recovery](01-06-di-recovery/README.md) | #28 | POC-02 |
| [01-07 Execution models](01-07-execution-models/README.md) | #29 | POC-03 |
| [01-08 Hooks](01-08-hooks/README.md) | #30 | POC-04 |
| [01-09 Output and stderr framing](01-09-output/README.md) | #31 | POC-04, POC-05 |
| [01-10 Metadata](01-10-metadata/README.md) | #32 | POC-06 |
| [01-11 Config engine](01-11-config-engine/README.md) | #33 | POC-07 |
| [01-12 TOML persistence](01-12-toml-persistence/README.md) | #34 | POC-08 |
| [01-13 Test isolation](01-13-test-isolation/README.md) | #35 | POC-09 |
| [01-14 Performance baselines](01-14-performance-baselines/README.md) | #36 | POC-10 |
| [01-15 Platform and features](01-15-platform-features/README.md) | #37 | POC-11 |
| [01-16 Evidence index and Stage 01 consolidation](01-16-evidence-index/README.md) | #38 | register-wide |
| [01-17 Cross-crate Coco composition](01-17-cross-crate-coco-composition/README.md) | #170 | POC-12 |
| [03-18 Macro compilation cost](03-18-macro-build-cost/README.md) | Stage 03 | POC-13 |
| [07-01 Config provenance spike](07-01-config-provenance-spike/README.md) | Stage 07.01 (phases 1–2) | POC-07 |

## Adding and closing an experiment

Number new directories after the stage/substage they serve
(`NN-MM-<slug>`), following the existing three series: Stage 01
research (`01-xx`), later stage substages (e.g. `03-18`), and
consolidation indexes (`01-16`). Every experiment README must record,
at minimum:

1. Title linking the issue and the plan/spec scope it evidences.
2. Exact build/run commands (toolchain, features, platform) used to
   produce the evidence.
3. Observed results — probes, tables or raw artifacts — including
   intentional failing controls, labeled as such.
4. What remains unverified or out of scope, stated explicitly.
5. Implication and decision state: the ADR, specification or plan
   section that owns the follow-up, or an explicit "no decision" note.
6. A line for the
   [open-evidence register](../docs/specifications/open-evidence.md) entry it
   feeds (create one if none exists).

Keep prototype locks, dependencies and entry points inside the
experiment directory. Do not copy them into the production workspace,
add the directory as a workspace member, or infer cross-platform
behavior of one spike from another spike's matrix.
