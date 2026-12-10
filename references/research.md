# Research references and decision history

These links are documentation pointers for implementation research, not claims of completed benchmarks or a verbatim archive of earlier searches.

## Rust and build system

- [Procedural macros](https://doc.rust-lang.org/reference/procedural-macros.html): hygiene and generated adapters.
- [Trait coherence](https://doc.rust-lang.org/reference/items/implementations.html#trait-implementation-coherence): overlapping impls.
- [Dyn compatibility](https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility): trait object restrictions.
- [Rust 2024](https://doc.rust-lang.org/edition-guide/rust-2024/index.html), [unsafe environment mutation](https://doc.rust-lang.org/edition-guide/rust-2024/newly-unsafe-functions.html).
- [Cargo features](https://doc.rust-lang.org/cargo/reference/features.html), [resolver](https://doc.rust-lang.org/cargo/reference/resolver.html), [profiles](https://doc.rust-lang.org/cargo/reference/profiles.html), [Cargo config](https://doc.rust-lang.org/cargo/reference/config.html).
- [Syn](https://docs.rs/syn), [Quote](https://docs.rs/quote), [trybuild](https://docs.rs/trybuild): candidates for macro implementation/testing.

## CLI and runtime

- [Clap](https://docs.rs/clap), [Arg](https://docs.rs/clap/latest/clap/struct.Arg.html), [Args](https://docs.rs/clap/latest/clap/trait.Args.html): selected parser, global options, groups and single-character shorts.
- Alternatives: [bpaf](https://docs.rs/bpaf), [argh](https://docs.rs/argh), [lexopt](https://docs.rs/lexopt); custom parser rejected absent fundamental limitation.
- [Tokio runtime](https://docs.rs/tokio/latest/tokio/runtime/index.html), [OnceCell](https://docs.rs/tokio/latest/tokio/sync/struct.OnceCell.html), [spawn_blocking](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html).
- Optional candidates: [inquire](https://docs.rs/inquire), [indicatif](https://docs.rs/indicatif), [tracing](https://docs.rs/tracing), [schemars](https://docs.rs/schemars).

## Configuration

- [Figment](https://docs.rs/figment), [config](https://docs.rs/config), [confique](https://docs.rs/confique).
- [Serde](https://serde.rs/), [TOML](https://docs.rs/toml), [toml_edit](https://docs.rs/toml_edit), [serde_json](https://docs.rs/serde_json).
- [directories](https://docs.rs/directories), [dotenvy](https://docs.rs/dotenvy), [tempfile](https://docs.rs/tempfile), [secrecy](https://docs.rs/secrecy), [keyring](https://docs.rs/keyring).
- [Git config](https://git-scm.com/docs/git-config): layered configuration inspiration.

## Evolution and rejected alternatives

Laravel Rust was considered as a foundation, then rejected as a dependency in favor of an independent Rust-native framework. Laravel-style services/singletons and route-like central composition remain inspirations. Hono/Axum-style heterogeneous handlers and Tower-style middleware were conceptual references; hooks selected over full middleware initially. Bags and partial bags rejected in favor of declaring only needed parameters. Descriptor generation chosen over replacing original functions or requiring an extra registration macro. Explicit composition chosen over discovery. Root command chosen over a separate application macro. Constructor annotations chosen over field injection; earlier manual factories/API and optional macros superseded by mandatory declarative API. Singleton/transient chosen over scoped/custom lifetimes. Ownership-specific injection chosen over universal Arc or Inject<T>. TOML only chosen over multiple formats. Direct JSON chosen over mandatory envelopes. Modular workspace chosen over two-crate layout. Tokio optional selected over mandatory async/custom runtime. TUI explicitly excluded. No fixed performance targets until measurements.

Earlier source searches and exact forum threads are not fully available in this record; these links are reconstructed canonical references and should be verified during POCs.

Inquire is selected as the sole official prompt provider (ADR-27); Dialoguer and Cliclack are possible third-party adapters, not official deliverables. Exact API and feature wiring remain subject to POC evidence.
