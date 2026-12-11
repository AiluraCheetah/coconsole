# Normative specification

Status: implementation target, not a released API or a claim that a prototype
has passed. This specification expresses the approved decisions at
[Stage 00.02](../../plan/00-project-foundation.md#substages); it does not approve
new ADRs, and this README approves nothing itself. See
[Precedence](#precedence) below for how Accepted ADRs, this specification,
`references/`, the plan, and GitHub issues relate. Use the
[open evidence register](open-evidence.md) for unresolved conflicts and
candidate choices. Do not implement an unresolved detail as though it were
approved.

MUST/MUST NOT denote requirements; SHOULD denotes a preference with room for
evidence; MAY denotes permission, not promised functionality. Keep stable
`SPEC-NN` identifiers when clarifying text. Rust examples linked or included
here are **illustrative and uncompiled** until validated, and do not define
signatures beyond what a requirement explicitly guarantees. No production code
or dependency selection is introduced by these documents.

## Precedence

This README approves nothing itself. It is the place where the accepted
decisions below are recorded as normative requirements.

- Only Accepted ADRs govern, and only as recorded in the normative SPEC.
- Proposed, Rejected, and Superseded ADRs govern nothing.
- If an ADR and the SPEC diverge, the SPEC governs until the SPEC is amended
  through the [ADR change process](../decisions/change-process.md).
- `references/` is design input, subordinate to Accepted ADRs and normative
  SPECs.
- The plan and GitHub issues track delivery and workflow; they do not override
  SPEC or ADR requirements. Issues record workflow and lifecycle; SPECs and
  ADRs bear the requirements content.

## ADR coverage

The plan references point to the relevant substages, not to separate decisions.
The source link in each row points to the decision group containing the named
ADR in the original register.

| Decision source                                                      | Normative section                           | Implementation plan                                                                                                                                                                                                                     |
| -------------------------------------------------------------------- | ------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [ADR-01](../../references/decisions.md#api-and-composition)          | [SPEC-01](commands.md#spec-01)              | [03.10, 03.17](../../plan/03-declarative-commands-and-parsing.md#substages)                                                                                                                                                             |
| [ADR-02](../../references/decisions.md#api-and-composition)          | [SPEC-02](commands.md#spec-02)              | [03.02–03.03, 03.10](../../plan/03-declarative-commands-and-parsing.md#substages)                                                                                                                                                       |
| [ADR-03](../../references/decisions.md#api-and-composition)          | [SPEC-03](commands.md#spec-03)              | [03.09](../../plan/03-declarative-commands-and-parsing.md#substages)                                                                                                                                                                    |
| [ADR-04](../../references/decisions.md#api-and-composition)          | [SPEC-04](commands.md#spec-04)              | [03.04–03.07](../../plan/03-declarative-commands-and-parsing.md#substages)                                                                                                                                                              |
| [ADR-05](../../references/decisions.md#api-and-composition)          | [SPEC-05](commands.md#spec-05)              | [03.12](../../plan/03-declarative-commands-and-parsing.md#substages)                                                                                                                                                                    |
| [ADR-06](../../references/decisions.md#api-and-composition)          | [SPEC-06](commands.md#spec-06)              | [03.04, 03.16](../../plan/03-declarative-commands-and-parsing.md#substages)                                                                                                                                                             |
| [ADR-07](../../references/decisions.md#api-and-composition)          | [SPEC-07](commands.md#spec-07)              | [03.13–03.15](../../plan/03-declarative-commands-and-parsing.md#substages)                                                                                                                                                              |
| [ADR-08](../../references/decisions.md#dependency-injection)         | [SPEC-08](dependency-injection.md#spec-08)  | [04.01–04.04](../../plan/04-dependency-injection.md#substages)                                                                                                                                                                          |
| [ADR-09](../../references/decisions.md#dependency-injection)         | [SPEC-09](dependency-injection.md#spec-09)  | [04.06–04.08, 04.13](../../plan/04-dependency-injection.md#substages)                                                                                                                                                                   |
| [ADR-10](../../references/decisions.md#dependency-injection)         | [SPEC-10](dependency-injection.md#spec-10)  | [04.09–04.11, 04.19](../../plan/04-dependency-injection.md#substages)                                                                                                                                                                   |
| [ADR-11](../../references/decisions.md#dependency-injection)         | [SPEC-11](dependency-injection.md#spec-11)  | [04.05, 04.17](../../plan/04-dependency-injection.md#substages)                                                                                                                                                                         |
| [ADR-12](../../references/decisions.md#dependency-injection)         | [SPEC-12](dependency-injection.md#spec-12)  | [04.12, 04.14–04.16](../../plan/04-dependency-injection.md#substages)                                                                                                                                                                   |
| [ADR-13](../../references/decisions.md#execution-and-io)             | [SPEC-13](runtime-and-io.md#spec-13)        | [05.02–05.06, 05.14](../../plan/05-application-runtime-and-lifecycle.md#substages)                                                                                                                                                      |
| [ADR-14](../../references/decisions.md#execution-and-io)             | [SPEC-14](runtime-and-io.md#spec-14)        | [05.15–05.17](../../plan/05-application-runtime-and-lifecycle.md#substages)                                                                                                                                                             |
| [ADR-15](../../references/decisions.md#execution-and-io)             | [SPEC-15](runtime-and-io.md#spec-15)        | [05.08–05.13, 05.19](../../plan/05-application-runtime-and-lifecycle.md#substages)                                                                                                                                                      |
| [ADR-16](../../references/decisions.md#execution-and-io)             | [SPEC-16](runtime-and-io.md#spec-16)        | [06.01–06.05, 06.15](../../plan/06-console-results-and-errors.md#substages)                                                                                                                                                             |
| [ADR-17](../../references/decisions.md#execution-and-io)             | [SPEC-17](runtime-and-io.md#spec-17)        | [06.08–06.14, 06.17–06.18](../../plan/06-console-results-and-errors.md#substages)                                                                                                                                                       |
| [ADR-18](../../references/decisions.md#configuration)                | [SPEC-18](configuration.md#spec-18)         | [07.01, 07.04, 07.16](../../plan/07-configuration-and-environment.md#substages)                                                                                                                                                         |
| [ADR-19](../../references/decisions.md#configuration)                | [SPEC-19](configuration.md#spec-19)         | [07.02, 07.05–07.11, 07.14–07.15](../../plan/07-configuration-and-environment.md#substages)                                                                                                                                             |
| [ADR-20](../../references/decisions.md#configuration)                | [SPEC-20](configuration.md#spec-20)         | [07.16–07.21](../../plan/07-configuration-and-environment.md#substages)                                                                                                                                                                 |
| [ADR-21](../../references/decisions.md#agents-packaging-and-quality) | [SPEC-21](quality-and-packaging.md#spec-21) | [09.02–09.10, 09.16](../../plan/09-human-and-ai-developer-experience.md#substages)                                                                                                                                                      |
| [ADR-22](../../references/decisions.md#agents-packaging-and-quality) | [SPEC-22](quality-and-packaging.md#spec-22) | [00.04–00.05](../../plan/00-project-foundation.md#substages); [02.09–02.11](../../plan/02-core-architecture.md#substages); [11.01–11.03](../../plan/11-quality-dogfooding-and-public-release.md#substages)                              |
| [ADR-23](../../references/decisions.md#agents-packaging-and-quality) | [SPEC-23](runtime-and-io.md#spec-23)        | [05.15–05.18](../../plan/05-application-runtime-and-lifecycle.md#substages)                                                                                                                                                             |
| [ADR-24](../../references/decisions.md#agents-packaging-and-quality) | [SPEC-24](quality-and-packaging.md#spec-24) | [08.01–08.14](../../plan/08-testing-infrastructure.md#substages)                                                                                                                                                                        |
| [ADR-25](../../references/decisions.md#agents-packaging-and-quality) | [SPEC-25](quality-and-packaging.md#spec-25) | [11.05–11.12](../../plan/11-quality-dogfooding-and-public-release.md#substages)                                                                                                                                                         |
| [ADR-26](../../references/decisions.md#agents-packaging-and-quality) | [SPEC-26](quality-and-packaging.md#spec-26) | [00.06–00.07](../../plan/00-project-foundation.md#substages); [09.14–09.15](../../plan/09-human-and-ai-developer-experience.md#substages); [11.13–11.14, 11.18–11.20](../../plan/11-quality-dogfooding-and-public-release.md#substages) |
| [ADR-27](../../references/decisions.md#prompt-provider)              | [SPEC-27](runtime-and-io.md#spec-27)        | [06.04](../../plan/06-console-results-and-errors.md#substages); [Stage 12](../../plan/post-mvp.md#stage-12--prompt-provider-work)                                                                                                       |
| [ADR-29](../../references/decisions.md#execution-and-io)             | [SPEC-16](runtime-and-io.md#spec-16)        | [06.15](../../plan/06-console-results-and-errors.md#substages)                                                                                                                                                                           |

The issue keeps the original design material in `references/` and the work
sequence in `plan/` unchanged.
