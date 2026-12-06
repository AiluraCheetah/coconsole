# ADR-20: Safe TOML editing

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Persistent edits must survive concurrent access without rewriting invalid files or leaking environment-only data.

## Decision

Cross-process locking and atomic writes where possible. Preserve comments, format and unknown fields. Invalid file: error, no mutation. Redact secrets; external secret storage optional. Never accidentally persist environment-derived values.

## Rationale

Locking the transaction and preserving the source document protect user data better than serializing the effective merged value.

## Alternatives

Whole-config rewrite and invalid-file replacement are rejected. External secret storage is optional.

## Consequences

Validate cross-platform replacement, locks, error recovery and redaction without assuming identical filesystem semantics.

## References

- [Original decision register: ADR-20](../../references/decisions.md#configuration)
- [Normative requirement SPEC-20](../specifications/configuration.md#spec-20)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#configuration).
- Implementation evidence: pending; see [POC-08: persistent storage](../specifications/open-evidence.md#poc-08); [POC-11: features and portability](../specifications/open-evidence.md#poc-11).
