# Changing a decision

Use this process for a change to an approved architectural contract, not for
a wording fix that preserves behavior. It supplements the existing
[repository work plan](../../plan/work-management.md) and does not change
organization-level review or PR policy.

## 1. Define and gather evidence

Open or link the governing issue. Identify the current ADRs and `SPEC-NN`
requirements affected, the user-visible behavior that would change, and why the
existing design is insufficient. Link the relevant [Stage 01 POC](../../plan/01-research-and-proofs-of-concept.md#substages)
or equivalent evidence. Record what was actually tested: links to results,
reproduction commands and revisions where applicable, platform/features,
observations or measurements, limits, and alternatives. Clearly distinguish
observations from assumptions and pending proof. A candidate library, an
illustrative code sample, or a plan substage alone is not validation.

Work that merely validates an approved design belongs to the
[evidence register](../specifications/open-evidence.md). No new accepted ADR
is implied by improving an experiment, editing a reference, or writing a
prototype.

## 2. Propose and review

Allocate the next unused ADR number, copy the [template](template.md), and add
a numbered index entry as **Proposed**. Never recycle an issued identifier.
For a replacement, list every affected ADR and link the old records in the
proposal. Open a PR under the existing review process with the issue and any
POC results linked. Discuss the tradeoffs and specification diff explicitly.
The maintainer must explicitly approve the architectural change and its
evidence in review. Silence, a POC test passing, or merging unrelated
implementation work does not approve a proposal.

Use these statuses:

| Status | Meaning |
| --- | --- |
| Proposed | Under consideration; does not change approved behavior |
| Accepted | Explicitly approved; implementation may still be pending |
| Rejected | Explicitly declined; record why and retain the record |
| Superseded | Previously accepted and replaced by a named accepted ADR |

Pending implementation evidence is not a separate ADR status. It describes the
proof available for a design decision or a question still to be decided.

## 3. Record the result and keep history

For acceptance, record the review link and outcome. In the same reviewed change,
mark the new ADR Accepted and each replaced ADR Superseded, add reciprocal links
(`Supersedes` / `Superseded by`), update the decision index and revise the
affected normative specification and traceability. Preserve unrelated
requirements. If the replacement changes only part of a contract, identify
which unchanged requirements carry forward so the scope is unambiguous. If no replacement is accepted, leave the old ADR and specification
in force; mark a rejected proposal as Rejected with the review and reason.

Do not rewrite or delete the superseded decision, its rationale, alternatives
or evidence. Retain its path and ID. A replacement is a new record, not a
silent edit to an old Decision section. Keep the original references available
as historical evidence and distinguish them from current implementation
requirements. Do not apply a new contract from an Accepted ADR before the
normative specification records it. Proposed, Rejected, and Superseded ADRs
govern nothing; see
[Precedence](../specifications/README.md#precedence).
