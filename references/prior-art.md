# Prior art and comparative research

This is a research map assembled from the earlier design discussions. Links are documentation/repository pointers, not fresh verification of current versions or adoption. No implementation or performance claims for Coconsole are implied.

## Frameworks and architecture

| Project | Relevant ideas | Decision for Coconsole |
| --- | --- | --- |
| [Laravel Rust](https://github.com/laravel/rust) | Console functions, annotated service constructors, lazy singletons and typed services | Inspiration only; no framework dependency or fork |
| [Laravel Artisan](https://laravel.com/docs/artisan) and [Laravel Zero](https://laravel-zero.com/) | Accessible commands, application conventions, configuration and generators | UX inspiration, not a PHP architecture port |
| [Symfony Console](https://symfony.com/doc/current/console.html) | Lazy commands, input options, lifecycle and testing | Study precise console semantics |
| [Axum](https://docs.rs/axum/latest/axum/) and [Tower](https://docs.rs/tower/latest/tower/) | Typed heterogeneous handlers, extraction, composition, middleware | Study adapters; no HTTP dependency; simple hooks initially |
| [Bevy ECS](https://docs.rs/bevy_ecs/latest/bevy_ecs/) | SystemParam and heterogeneous functions | Study type-level parameter resolution; no ECS dependency |
| [Dptree](https://docs.rs/dptree/latest/dptree/) / [Teloxide](https://github.com/teloxide/teloxide) | Injectable functions and dynamic dependency resolution | Study type erasure and DI; avoid panic-based resolution |
| [Abscissa](https://github.com/iqlusioninc/abscissa) | App lifecycle, typed configuration, components, CLI and persistent apps | Key application-core reference |
| [Cling](https://docs.rs/cling/latest/cling/) | CLI handlers and grouped arguments on Clap | Compare heterogeneous handler approach |
| [Clawless](https://clawless.rs/) | Declarative commands and modular CLI scaffolding | Study ergonomics; no TUI |
| [Springtime](https://docs.rs/springtime/latest/springtime/) | DI and application runner separation | Study application/entry-point separation |
| [App Frame](https://docs.rs/app-frame/latest/app_frame/) | Dependency graphs and persistent services | Study graph guarantees without adopting a supervisor |
| [Incur](https://github.com/gakonst/incur-rs) / [Incurs](https://github.com/douglance/incurs) | Agent-oriented metadata, structured output, skills and MCP | Study agent contracts; advanced integrations deferred |
| [CTL Core](https://docs.rs/ctl-core/latest/ctl_core/) | Typed output and optional CLI capabilities | Study feature modularity |
| [Fire](https://docs.rs/fire/latest/fire/) | Functions as CLI entry points | Compare root command ergonomics |
| [Zora](https://docs.rs/zora/latest/zora/) / [CarLI](https://docs.rs/carli/latest/carli/) | Command trees, execution hooks and testable I/O | Compare smaller CLI frameworks |
| [Dynamic CLI](https://github.com/biface/dynamic-cli) | Dynamic command/plugin definitions | Alternative, not selected |
| [Apalis](https://github.com/apalis-dev/apalis) | Worker infrastructure | Optional consumer integration; no own queue engine |
| [System Service](https://docs.rs/system-service/latest/system_service/) | Signals and daemon lifecycle | Study platform behavior |
| [.NET Generic Host](https://learn.microsoft.com/en-us/dotnet/core/extensions/generic-host) | Shared DI, lifecycle and configuration independent of HTTP | Conceptual reference only |

Other exploratory pointers: [Summer RS](https://github.com/summer-rs/summer-rs), [Cordis](https://github.com/dshbox/cordis-rs), [Upwell](https://docs.rs/upwell/latest/upwell/), [RustClamp](https://rustclamp.com/). Outside Rust: [NestJS Commander](https://docs.nestjs.com/recipes/nest-commander), [Cobra](https://github.com/spf13/cobra), [AdonisJS Ace](https://docs.adonisjs.com/guides/ace/introduction), [Oclif](https://oclif.io/), [Spectre.Console](https://spectreconsole.net/). Their conventions are not binding on Coconsole.

## Heterogeneous functions: technical reading

- [Rust Users Forum: Common data type for functions with different parameters (e.g. axum route handlers)](https://users.rust-lang.org/t/common-data-type-for-functions-with-different-parameters-e-g-axum-route-handlers/90207).
- [Axum Handler trait](https://docs.rs/axum/latest/axum/handler/trait.Handler.html) and [source](https://docs.rs/axum/latest/src/axum/handler/mod.rs.html).
- [Axum FromRef](https://docs.rs/axum/latest/axum/extract/trait.FromRef.html): explored for partial bags; bags subsequently rejected.
- [Dptree DI source](https://docs.rs/dptree/latest/src/dptree/di.rs.html).
- [Bevy SystemParam](https://docs.rs/bevy_ecs/latest/bevy_ecs/system/trait.SystemParam.html).
- [Rust variadic generics design notes](https://github.com/rust-lang/lang-team/blob/main/src/design_notes/variadic_generics.md).
- [Rust function attributes](https://doc.rust-lang.org/reference/items/functions.html), [namespaces](https://doc.rust-lang.org/reference/names/namespaces.html), [procedural macros](https://doc.rust-lang.org/reference/procedural-macros.html).
- [inventory](https://docs.rs/inventory/) / [linkme](https://docs.rs/linkme/) were explored for distributed registration; explicit composition selected instead.

The central finding: Rust has no general stable variadic generics; tuple-based generic traits can emulate arity (as in Axum), but the chosen #[command] macro can generate one specialized adapter per function, removing the need for a fixed arity ladder for annotated functions. A homogeneous erased invocation boundary retains typed parameter extraction within each adapter.

## Agent and command-line conventions

- [Command Line Interface Guidelines](https://clig.dev/).
- [JSON Schema](https://json-schema.org/).
- [Agent CLI Guidelines](https://aclig.dev/) and [CLI Spec](https://clispec.dev/) were discussed as candidate standards; verify status and exact contracts before adopting.
- [Model Context Protocol](https://modelcontextprotocol.io/) and [rmcp](https://docs.rs/rmcp/) are future optional adapter references, not MVP dependencies.

## Library candidates

Clap selected; optional Tokio selected.

Syn, Quote, proc-macro2, trybuild, Serde, serde_json, Schemars, TOML/toml_edit, directories, dotenvy, tempfile, secrecy/keyring, tracing, inquire/dialoguer, indicatif, tabled and assert_cmd are implementation candidates, not all mandatory dependencies.

Crossterm only if linear terminal behavior justifies it; Ratatui excluded.

Figment, config and confique were evaluated conceptually; Figment vs own lightweight loader remains the explicit comparison.

For licensing, inspect the actual license of any copied code and preserve required notices. Do not assume that inspiration authorizes copying without review.
