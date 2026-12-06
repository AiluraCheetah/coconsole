# 01.14: Synthetic CLI performance baselines

Issue [#36](https://github.com/ailuracollective/coconsole/issues/36) ·
[SPEC-25](../../docs/specifications/quality-and-packaging.md#spec-25) ·
[POC-10](../../docs/specifications/open-evidence.md#poc-10).

## Reproduce on Linux

With the repository toolchain and Python 3.10+ installed, run from this
experiment directory:

```sh
cargo fetch --locked
python3 bench.py --samples 5 --repeat 100000 --output evidence-local.json
```

This synthetic binary registers 1, 10, 100 or 500 command names at invocation
time and selects the final one; every tier runs the same checksum computation
once and 100,000 times. Verify the checksum on every sample. Five cumulative
feature tiers compare standard-library parsing, Clap, a manually supplied
service with Clap, the same service with Serde/TOML parsing, and finally the
same workload inside a current-thread Tokio runtime. The config tiers parse
the same embedded constant; this does not model reading a real config file.
No deliberate runtime work beyond the one yield is added to the Tokio tier.

## Evidence

[Raw Linux run](evidence-linux.json): five process samples per tier × scale ×
repetition, with order rotated between samples. Each `samples` row has field
order given in `sample_fields`. Each tier has one clean release build from a
distinct Cargo target with a warmed crate cache; both cold-build timing and
disk usage include all target artifacts, not just the consumer binary.

| Tier | Stripped executable bytes | Resolved normal/build dependencies | Median process ms, 1 command / 1 operation | Median process ms, 500 commands / 1 operation |
| --- | ---: | ---: | ---: | ---: |
| std | 364,968 | 0 | 1.623 | 1.110 |
| Clap | 832,144 | 11 | 1.453 | 1.835 |
| Clap + service | 832,464 | 11 | 1.895 | 1.738 |
| Clap + service + TOML | 1,058,480 | 24 | 1.554 | 2.373 |
| Clap + service + TOML + Tokio | 1,142,792 | 26 | 1.452 | 1.877 |

Process wall-clock includes the launcher boundary, registration, selection,
configuration, measurement/reporting, and handler. Handler wall-clock is a
separate in-process measurement. Allocation counts and requested bytes are
allocator call counters before reporting; they include instrumentation and
are not live allocations. Thread count is sampled inside the running runtime.
Peak RSS up to the measurement point comes from Linux `VmHWM`; the raw
launcher high-water RSS is reported separately because accounting can include
pre-exec launcher state. The raw numbers are not portable budgets.

## Recommendation and limits

Use the matched inputs and checksum as a regression harness later; retain cold
build, allocation and resource metrics alongside wall-clock. At 500 commands,
the Clap tier made 1,560 allocation calls versus 511 for std in this harness.
Small latency differences overlap run noise. This run used a shared virtual
Linux host, only one build per tier and warmed dependency downloads. Dynamic
registration isolates runtime scale, so it does not measure size growth of
statically generated commands. The std control does not implement Clap's help,
completion, or rich diagnostics. The manual service is stack allocated and
does not model a DI container. These results justify no numeric performance
budget, supported platform claim, or production dependency decision.
