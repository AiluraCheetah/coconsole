# ADR-17: Return values, JSON and exit status

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Both human-friendly commands and automation need predictable results and exit conventions.

## Decision

Native returns (), String, ExitCode, compatible `Result<T,E>`. Custom output through CommandOutput, optional derive; JSON gated by features. Successful JSON is direct data. Structured errors on stderr. Exit 0 success, 1 general failure, 2 invalid usage, custom codes permitted.

## Rationale

Native returns and explicit custom output avoid making every command adopt a universal response wrapper.

## Alternatives

Mandatory success envelopes and mandatory serialization for text-only custom output were not selected.

## Consequences

Keep success data direct; test native/custom coherence, error framing and output ordering without inventing a result schema.

## References

- [Original decision register: ADR-17](../../references/decisions.md#execution-and-io)
- [Normative requirement SPEC-17](../specifications/runtime-and-io.md#spec-17)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#execution-and-io).
- Implementation evidence: pending; see [POC-04: hooks and finalization](../specifications/open-evidence.md#poc-04); [POC-05: outputs and framing](../specifications/open-evidence.md#poc-05).
