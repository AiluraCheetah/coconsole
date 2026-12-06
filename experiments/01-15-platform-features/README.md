# 01.15: Platform and feature feasibility

Issue [#37](https://github.com/ailuracollective/coconsole/issues/37) ·
[SPEC-22/SPEC-26](../../docs/specifications/quality-and-packaging.md) ·
[POC-11](../../docs/specifications/open-evidence.md#poc-11).

## Reproduce natively

From this directory on the host under test, use the repository's pinned
rustup toolchain and Python 3.10+:

```sh
cargo fetch --locked
python3 run-matrix.py --output evidence-local.json
```

On Windows use `python run-matrix.py --output evidence-local.json` (or the
installed Python 3 launcher). The harness runs `cargo tree --locked` for
normal/build dependencies and Tokio features, then `cargo test --locked` for
each variation. It records the compiler, flags, dependency trees and concrete
passing test names; each subprocess has a 180-second watchdog. An optional
dependency missing or appearing unexpectedly is a failure.

## Observed evidence

[Raw local evidence](evidence-linux.json): Rust stable 1.100.1, x86_64 Linux.

| Variation | Linux passed tests | Observed optional dependencies |
| --- | ---: | --- |
| Minimal sync/no default features | 4 | None |
| Default JSON | 5 | serde_json |
| Explicit JSON opt-in | 5 | serde_json |
| Current-thread async, JSON off | 5 | tokio; multithread off |
| Multithread opt-in, JSON off | 6 | tokio with rt-multi-thread |
| Config only | 5 | toml |
| Signals and locks | 6 | ctrlc and fs2 |
| All features unified | 10 | All five; tokio multithread on |

The native tests use child processes for path arguments, pipe breakage,
explicit exit codes and file contention. On Unix they separately verify exact non-UTF-8 argv bytes and exercise the
filesystem response. The [first macOS run](https://github.com/ailuracollective/coconsole/actions/runs/47629499676)
observed EILSEQ when creating the same filename that succeeds on Linux.
On macOS accept only that specific rejection or an actual successful read;
verify a rejected path returns a nonzero status, stderr, and no stdout. Linux
still requires the real file round-trip. Unix SIGINT is sent **after** the child
reports its handler ready. On Windows they check native wide `OsString` preservation in memory
and console handler registration; the fixture does **not** send a Windows
console interrupt or claim arbitrary UTF-16 path validity. macOS uses the Unix
cases, but passing on Linux is not a substitute for a macOS run.

This committed artifact observes only Linux. Run the same matrix on native
Windows and macOS and check the artifacts before reporting either as passed.
An architecture/runtime dependency appearing in minimal sync should block the
candidate; a full-feature build alone is insufficient because feature
unification can mask accidental enabling. This is not a production feature
catalog, a portability or support guarantee, or evidence of an MSRV below
the one tested toolchain. Signals beyond the single interrupt handshake, network
filesystems, and exact Windows termination behavior are unresolved.
