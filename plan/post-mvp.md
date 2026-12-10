# Post-MVP roadmap (conditional)

These stages are potential work outside alpha requirements and promises. Each requires a real use case and an architectural/cost review. No dates.

| Stage | Area | Potential capabilities |
| --- | --- | --- |
| 12 | Advanced terminal interaction | Optional linear prompts with Inquire as sole official provider and public custom-provider contract; tables, spinners and progress |
| 13 | Advanced dependency injection | Scoped services and justified capabilities |
| 14 | Agent ecosystem | Skill generation and optional MCP adapter |
| 15 | Advanced configuration | Reusable config commands and external secret storage |
| 16 | Advanced application lifecycle | REPL if justified and existing runtime integration |
| 17 | Ecosystem expansion | Optional integrations with other libraries |
| 18 | Framework stabilization | Public stability and preparation for v1.0 |

TUI remains excluded permanently, including official optional extensions. No own HTTP framework, ORM, runtime, queues, workflow engine or process supervisor. Consumers remain free to integrate other libraries independently.

## Stage 12 — Prompt provider work

- Define provider-neutral descriptors, results, errors and capability contract independent of Clap and Inquire.
- Implement declarative root-only registration and a single immutable application-scoped provider; reject duplicate registrations and all runtime replacement paths.
- Ship Inquire as the only official adapter; make contracts available without Inquire. Document a third-party adapter example, not an additional maintained adapter.
- Verify shared conformance tests, isolated root composition, cancellation, terminal restoration, secrets, noninteractive execution, JSON framing and dependency feature matrix. Preserve Stage 06 stream contracts.
- Exact feature names and public signatures are not fixed in this plan. No TUI or manual registration API.
