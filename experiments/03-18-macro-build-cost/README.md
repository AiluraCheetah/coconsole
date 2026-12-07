# 03.18: Compilation cost of declarative commands

This experiment compares the supported `#[command]` path with a technical
handwritten control. **The control uses the hidden generated-code ABI only for
measurement.** It is not an alternative application API.

Both variants use the same facade, command IDs, flags, registration order,
Clap parser, synchronous dispatch and result renderer. The runtime sample
starts the executable, selects the last command and checks its exact output.
It measures process wall time, not isolated handler cycles. The handler edit
changes only its result expression; the metadata edit changes the last
command's short spelling, using identical Rust-level inputs and behavior.

## Reproduce on Linux

Use the repository's pinned Rust toolchain, Python 3 and GNU strip.

```sh
cargo fetch --locked
python3 experiments/03-18-macro-build-cost/bench.py --samples 3 --runtime-samples 7 \
  --output /tmp/coconsole-macro-cost.json
```

For the paired 500-command optimization experiment, use a second checkout
of the measured base revision and apply `quote-without-reparse.patch` there with `git apply --unidiff-zero`.
Pass its absolute path as `--candidate` to the same command. The patch is
experimental and not part of the production macro unless explicitly stated
in the results.

Each clean release measurement uses a fresh Cargo target directory after
dependency downloads have been cached. Host-only timings build
`coconsole-macros` and its transitive dependencies into a fresh target
without the consumer or Clap; this is wall time, not a sum of compiler CPU
times. The warm dev target keeps dependency artifacts and enables incremental
compilation; the initial build and reset between edits are not timed.
Alternating variant order reduces time-order bias; it does not eliminate
shared-runner noise. Clean and warm rows answer different questions, so
do not subtract one from the other.

The data report includes raw wall-time samples, medians with min–max spread,
release executable sizes after stripping, process runtime samples and the
exact normal/build feature graph for the proc macro.

## Measured result

[Raw results](evidence-linux.json) were recorded against `f70c79ee6a694fbc7bc1112a30be8fc5b2788592223f8497b357f3939989b9b4`
with Rust 1.100.1 on Linux x86_64 (Linux-6.18.64-x86_64-with-glibc2.41), AMD EPYC 9V74 80-Core Processor,
9 CPUs available and 4 Cargo jobs. There are
three build samples per variant/scale and seven process runs per clean binary.
The checkout marked dirty in the baseline data contains the untracked
measurement harness only; the candidate has the attached experimental patch.

All times below are milliseconds, as median (min–max). Sizes are stripped
executable bytes. Runtime intervals pool the 21 process launches per row.

| Commands | Variant | Clean release | Warm body edit | Warm metadata edit | Stripped bytes | Process runtime |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | manual | 4997.4 (4708.1–5711.9) | 119.7 (115.7–123.8) | 114.0 (111.9–147.8) | 873,968 | 1.0 (0.9–1.4) |
| 1 | attribute | 5012.1 (4862.8–5247.6) | 134.5 (124.4–143.9) | 126.2 (118.0–145.5) | 874,152 | 1.1 (0.9–6.7) |
| 100 | manual | 5529.5 (5275.6–6259.0) | 218.0 (198.0–221.7) | 197.7 (189.3–207.9) | 972,960 | 1.6 (1.3–2.7) |
| 100 | attribute | 5954.5 (5946.2–6312.7) | 429.3 (374.8–630.8) | 387.4 (369.7–422.3) | 996,272 | 1.6 (1.2–2.4) |
| 500 | manual | 8188.5 (7863.8–8296.0) | 485.5 (420.3–643.8) | 457.5 (451.3–604.9) | 1,354,192 | 3.8 (3.0–14.7) |
| 500 | attribute | 10595.6 (10202.5–10666.2) | 1782.3 (1432.1–1911.4) | 1610.8 (1478.3–1725.9) | 1,476,784 | 3.6 (3.1–6.4) |
| 500 | candidate | 10020.6 (9644.7–10139.1) | 1499.6 (1312.5–1785.4) | 1685.1 (1585.0–1701.3) | 1,476,800 | 3.7 (3.0–5.5) |

The host-only release build measured **4,755 ms** (4,027–5,086) for the
baseline, and **4,806 ms** (4,389–5,266) for the candidate. Both facade
controls pay the same host dependency graph. The isolated measurement
is not a number to subtract from end-to-end builds because Cargo can
build host and target artifacts in parallel.

### Interpretation

- At one command, the clean median differs by 15 ms, within the observed
  spread. At 100 commands the attribute adds about 0.21 s to a body edit
  and 0.19 s to a metadata edit in this run. At 500 commands those gaps
  increase to about **1.30 s** and **1.15 s**, respectively; the clean
  release gap there is about **2.41 s**. The clean gap is not the cost of
  every edit, but the incremental gap at 500 is real in this workload.
- The 500-command attribute binary is 122,592 bytes larger (+9.1%) in
  this integrated workload. That differs from the earlier isolated
  descriptor-only result; this is not a contradiction. Runtime ranges
  overlap across the paired variants, so these samples do not establish
  a latency regression or an equivalence budget.
- The candidate stops parsing generated metadata tokens back into a Syn
  AST only to quote them again. At 500 commands, clean builds improved
  in all three pairs (median 10.60 → 10.02 s), and the warm body median
  improved (1.78 → 1.50 s), but one of three paired body edits was slower.
  The metadata median went the other way (1.61 → 1.69 s; two of three
  paired edits slower). The host median stayed within noise; the
  stripped executable changed by only 16 bytes vs the existing macro.
  The exact macro fixtures passed on the candidate.

### Decision

Do not land the candidate from this run: it did not consistently improve
the edit paths that motivated this issue. Keep the simpler behavior
unchanged and retain the benchmark and candidate for future work on very
large declarations. Investigating the host graph found that the current
macro uses Syn's full item/signature AST and the dependency-name resolver;
removing either is not justified by the measured candidate and risks
diagnostics or renamed-dependency behavior. This does not rule out
reducing expansion size in a future paired study.

Do not add a wall-clock CI budget from a single shared Linux runner and
three samples. Keep checksum, runtime outcome and compile diagnostics as
hard gates; treat compile times, runtime and byte counts as evidence for
repeatable comparisons, not portable thresholds.
