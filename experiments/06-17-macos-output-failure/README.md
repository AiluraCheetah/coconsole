# 06.17: macOS output-failure evidence (#88, D41)

Does the output-failure matrix (immediate broken pipe, partial write,
other write/flush failures, stderr-failure stop) behave per
[SPEC-17](../../docs/specifications/runtime-and-io.md#spec-17) on
macOS? This record answers from observed hosted-CI results and names
every class that remains uncovered on macOS.

D41 recorded macOS as manual-evidence-only because, at decision time,
macOS was not in CI. Issue #52 re-enabled the macOS CI test leg
(2026-12-11), which supersedes that premise: the matrix rows now run
on macOS in CI. The recording environment for this record is Linux
(WSL2, x86_64) with no local macOS host, so **no local manual macOS
run is claimed**; the observed results below are the hosted macOS
CI leg's, transcribed from its job log.

## Host and commands

- Runner: GitHub Actions `macos-latest`, image `macos-26-arm64`
  version `20261207.0551.1`; macOS 26.7.3 (25G342); runner version
  2.338.2; region westus (MacCloud).
- Toolchain: the pinned development toolchain, `cargo 1.100.1`.
- Workflow: `.github/workflows/ci.yml`, `build` job, matrix leg
  `(macos, macos-latest)`.
- Run: 49065306656, job 150926721164 (conclusion: success):
  <https://github.com/ailuracollective/coconsole/actions/runs/49065306656>.
  Head `949f2e163b67572b6d27955bcdd9bdcf600b0820`, 2026-12-13. The head
  descends from `604b3ac` (main at recording time) with a delta
  confined to `.release-please-manifest.json`, `Cargo.lock`, and
  `crates/coconsole-test-support/{CHANGELOG.md,Cargo.toml}`; the
  `git diff` against `604b3ac` for
  `crates/coconsole/src/output`, `crates/coconsole/tests/text_output.rs`,
  and `crates/coconsole/tests/machine_output.rs` is empty, so the
  observed rows cover the current tree's output pipeline verbatim.
- Exact job steps that exercise the matrix (both observed `ok`):
  - `cargo test --workspace --locked`
  - `cargo test -p coconsole --no-default-features --locked`

## Per-class observed results on macOS

Each row below was observed `ok` in both steps of the macOS job
(2026-12-13T04:15Z). Status and byte counts are the assertions in
`crates/coconsole/tests/text_output.rs`.

| Stream and class | Probe | Sink | Observed result |
| --- | --- | --- | --- |
| stdout, immediate `BrokenPipe` (write) | `stdout_immediate_broken_pipe_maps_to_141_with_write_diagnostic` | synthetic | status 141, 0 bytes accepted, no flush attempted, write diagnostic on stderr |
| stdout, immediate `BrokenPipe` (real pipe) | `real_closed_pipe_broken_pipe_maps_to_141` (`#[cfg(unix)]`) | real closed pipe | status 141, stderr line starts `could not write command result to stdout:` and names the broken pipe |
| stdout, immediate `BrokenPipe` (flush) | `stdout_flush_broken_pipe_maps_to_141_with_flush_diagnostic` | synthetic | status 141, flush diagnostic |
| stdout, partial write | `stdout_partial_write_maps_to_failure_and_accepted_bytes_stand` | synthetic | status 1, 3 bytes accepted (`pay`) stand, partial-write diagnostic names the count |
| stdout, other write failure | `stdout_other_write_failure_maps_to_failure_with_write_diagnostic` | synthetic (`PermissionDenied`) | status 1, write diagnostic |
| stdout, flush failure | `stdout_flush_failure_maps_to_failure_with_flush_diagnostic` | synthetic | status 1, 8 bytes accepted into the sink (`payload\n`), flush diagnostic |
| stderr, write failure | `stderr_write_failure_keeps_primary_status_without_retry` | synthetic | decided status 2 stands, exactly 1 write attempt, no retry or flush |
| stderr, flush failure | `stderr_flush_failure_keeps_primary_status` | synthetic | decided status 2 stands |
| stderr failure while reporting a stdout failure | `stderr_failure_while_reporting_stdout_failure_keeps_mapped_status` | synthetic | mapped status 141 stands, exactly 1 diagnostic attempt |

Supplementary `output` unit/probe rows also observed `ok` on macOS
in the same steps: `machine_stderr_flush_failure_keeps_primary_code`,
`machine_stdout_partial_write_folds_partial_diagnostic_and_maps_failure`,
`probes::stdout_flush_broken_pipe_after_empty_payload_maps_to_141`,
and `probes::text_stdout_partial_write_supersedes_secondary_custom_code`.

## Uncovered on macOS (named, not claimed)

- Real-pipe forms of partial write, other write/flush failure, and
  stderr failure remain synthetic-sink only. The sole real-pipe
  probe is the immediate broken-pipe row.
- The `machine_output` integration target (`--features json`): the
  macOS build job has no `--features json` step, so the machine
  document folding rows are not evidenced on macOS by this run.
- A local manual run on a maintainer-owned macOS host: not
  performed (no macOS host in the recording environment). This
  artifact records hosted-CI observation instead.
- Windows real-pipe coverage is unchanged by this record and
  remains unavailable, as recorded in
  [ADR-32](../../docs/decisions/ADR-32.md).

## Conclusion

Every evidenced class behaves per the SPEC-17 / ADR-32 matrix on
macOS, including the real closed-pipe row mapping to 141. The
classes listed above stay recorded as uncovered on macOS rather
than claimed. SPEC-17, ADR-32, and the Stage 06 completion gate
wording point at this record (#88, closing the D41 macOS leg).
