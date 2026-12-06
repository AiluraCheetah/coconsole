# Historical alternatives

The original [rejected and superseded options](../../references/decisions.md#superseded-decisions-and-rejected-options)
and [research chronology](../../references/research.md#evolution-and-rejected-alternatives)
remain intact. This page maps them to their replacements or governing decisions,
not to new numbered ADRs. Earlier ideas without recorded approval are not
retroactively labeled Accepted or Superseded ADRs.

| Historical direction | Disposition and current contract |
| --- | --- |
| Laravel Rust as a dependency or fork | Rejected; an independent Rust-native framework retains inspiration only. [ADR-01](ADR-01.md) |
| Parallel manual public API and manual factories | Superseded by declarative public composition and generated service descriptors. [ADR-01](ADR-01.md), [ADR-08](ADR-08.md) |
| Public bags or partial bags; mandatory `Inject<T>` | Rejected; declare just the required arguments and dependencies. [ADR-04](ADR-04.md) |
| Replacing the original function or requiring a separate registration/application macro | Not selected; preserve callable functions and use explicit composition, including a small root application. [ADR-02](ADR-02.md), [ADR-05](ADR-05.md) |
| Auto-discovery as the default | Not selected; explicit descriptor registration. [ADR-02](ADR-02.md) |
| Struct-field injection or scoped/custom lifetimes in the initial API | Field injection excluded initially; scoped/custom lifetimes deferred. [ADR-08](ADR-08.md), [ADR-09](ADR-09.md) |
| Universal `Arc` and silent singleton cloning | Rejected; use ownership-specific transient and singleton injection. [ADR-09](ADR-09.md) |
| Optional public-facade macros or two-crate layout | Superseded by mandatory declarative macros and the modular workspace. [ADR-22](ADR-22.md) |
| Mandatory async or Tokio, or a framework-owned runtime | Rejected; preserve sync-only and optional Tokio async paths. [ADR-13](ADR-13.md) |
| Custom parser without a fundamental limitation; multi-character short options | Rejected; Clap and optional single-character shorts. [ADR-07](ADR-07.md) |
| Full middleware as the initial lifecycle contract | Not selected for the initial scope; ordered hooks instead. [ADR-15](ADR-15.md) |
| Mandatory machine response envelopes | Rejected; successful JSON carries direct data. [ADR-17](ADR-17.md) |
| Multiple official persistent configuration formats | Rejected; TOML only. Figment vs. an own loader is still pending, not a rejected or accepted engine. [ADR-18](ADR-18.md) |
| TUI/Ratatui integration | Excluded, not an optional feature. [ADR-22](ADR-22.md) |
| Commercial competition as the primary goal | Rejected; usefulness for real console applications is the priority. [Vision](../../references/vision.md#scope) |
| Fixed illustrative binary size, startup and memory targets | Not accepted budgets; measure equivalent baselines first. [ADR-25](ADR-25.md) |

The [research references](../../references/prior-art.md) are leads, not adopted
dependencies. The [evidence register](../specifications/open-evidence.md)
tracks undecided questions and the proof needed to resolve them.
