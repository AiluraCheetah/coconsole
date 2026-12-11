# ADR-29: Noninteractive Console reads

## Status

Accepted. Maintainer decision via the Stage 06 coordinator, 2026-12-11,
for issue #25 (06.15). Repository review: [PR #47](https://github.com/ailuracollective/coconsole/pull/47).
Extends ADR-16; it supersedes nothing.

## Context

[SPEC-16](../specifications/runtime-and-io.md#spec-16) requires that
noninteractive execution never hang waiting for input, while decisions
D30/D31/D44 leave the concrete outcome to 06.15: caller-supplied
interactivity wins over detection, interactive reads may block with
only test harnesses bounding them, and active machine mode makes
`Console` reads return the classified unavailable outcome. Issue #20
owns the machine-mode API and has not merged, so that cell cannot land
behind its seam yet. The exact error kind and message had no committed
definition.

## Decision

A `Console` composed noninteractive at the composition root —
`Console::with_interactive(false)`, with `Console::interactive()`
reporting the policy — refuses `Console::read_line` before the source
is touched. The refusal is the classified unavailable-input outcome:
an `std::io::Error` of kind `Unsupported` with the fixed message
`input unavailable: noninteractive mode`. `read_line` keeps its
`io::Result<usize>` signature; no new error type is introduced.

Every facade is interactive by default, the terminal snapshot never
decides interactivity (D30), and interactive reads keep blocking
semantics with no readiness polling (D31) — only the shared test
harness bounds them (D45). End of input on the interactive path stays
the standard `Ok(0)` success; EOF is not the classified outcome.

The machine-mode cell (D44) remains pending: when #20 merges, active
machine mode makes reads noninteractive through this same composition
seam by coordinated rebase of the #25 slice. No parallel mode
mechanism is introduced here.

## Rationale

Composing interactivity on the facade follows the existing injected
snapshot pattern (06.06): one explicit caller value, no per-read
process-global lookup, and no signature break. Gating before the read
path — rather than inside it — is what guarantees a refused read
never blocks, never polls readiness, and consumes no input.

## Alternatives

- A new public error enum: rejected; it would break the established
  `io::Result` read signature for one outcome.
- Classifying EOF itself: rejected; `Ok(0)` at EOF is the pinned
  `BufRead` contract from 06.01 and existing tests.
- Inventing a second mode mechanism ahead of #20: rejected; machine
  mode arrives only through the #20 seam.

## Consequences

Handlers composed noninteractive receive the classified error instead
of blocking; interactive behavior is unchanged. Follow-up: land the
machine-mode cell after #20 merges (coordinated rebase), so the
pending cell in SPEC-16's noninteractive paragraph closes.

## References

- [SPEC-16](../specifications/runtime-and-io.md#spec-16)
- [ADR-16](ADR-16.md)
- [Stage 06, 06.15](../../plan/06-console-results-and-errors.md)
- Issue #25; machine-mode seam owned by issue #20

## Evidence

Slice D gate `cargo test -p coconsole --features json --test noninteractive --locked`
(9 cases over injected streams with the shared harness) plus the
unchanged `console_streams` pins on the final PR SHA. The machine-mode
cell's evidence lands with its post-#20 integration.
