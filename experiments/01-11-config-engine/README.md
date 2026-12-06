# 01.11: Configuration engine comparison

This unpublished standalone Cargo workspace is the experiment for [issue #33](https://github.com/ailuracollective/coconsole/issues/33). It does not change the production workspace or select a configuration engine.

## Question and method

Can Figment and a lightweight TOML merge meet the same typed, layered configuration contract? Each engine receives the same TOML tables, including injectable environment and explicit overrides. Both run the same typed Serde deserialization contract and semantic checks after priority order defaults < user < project < environment < overrides. Both report origins for the same schema leaves. The light variant implements recursive table merge/provenance; the Figment variant uses five named providers and metadata lookup. The distance between the implementations is informative, but these are not full production loaders.

The fixtures assert recursive table overlay, replace-not-append arrays, correct leaf provenance, typed failures, invalid port/worker rejection, and token redaction from config diagnostics. An injected dotenv value and injected environment value are composed in both possible orders; both engines agree in each case. No test mutates the real process environment or claims to settle the precedence of dotenv. The prototype does not parse complete dotenv syntax.

## Reproduce

From this directory with the repository's pinned toolchain, Rust 1.100.1:

```sh
cargo fmt --all -- --check
cargo test --locked
cargo test --locked --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
python3 benchmark.py
```

The tests passed with and without the Figment feature. The benchmark requires Linux procfs, Python 3 and GNU strip or compatible. It builds two independently linked, default release-profile binaries; both are stripped identically. Each timed invocation verifies the requested number of completed loads. Timing includes process launch and stdout piping, with one warm-up and alternating variant order. The workload reconstructs the deterministic inputs each iteration; no filesystem I/O/real environment parsing is timed. RSS is the highest in-process Linux VmHWM among five runs of 2,000 loads.

## Observed results

[Raw sample summary](benchmark-results.txt), Linux x86_64 cloud sandbox, Rust 1.100.1:

| Engine | Stripped size (bytes) | One load incl. process launch, median of 30 (ms) | 2,000 loads incl. launch, median of 5 (ms) | Peak RSS, max of 5 (KiB) |
| --- | ---: | ---: | ---: | ---: |
| Lightweight | 671,976 | 3.133 | 27.252 | 1,432 |
| Figment | 895,488 | 4.044 | 110.979 | 1,624 |

One noisy microbenchmark supports further exploration, not a performance budget, an MSRV claim, or a production dependency choice. The lightweight merge owns more correctness burden (type replacement, paths and provenance); Figment supplies provider/metadata abstractions but introduces conversion/metadata overhead in this fixture. Prefer widening the comparable tests to real files, larger and heterogeneous shapes, dotted keys, environment mapping rules and provenance expectations before choosing either. Test the final dotenv syntax/precedence separately. See the [Figment merge API](https://docs.rs/figment/0.10.19/figment/struct.Figment.html#method.merge).
