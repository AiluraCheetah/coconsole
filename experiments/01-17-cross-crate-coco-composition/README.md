# 01.17: Cross-crate Coco composition and grafting (issue #170)

Evidence for cross-crate composition using existing declarative API.

## Build/run

```sh
cd experiments/01-17-cross-crate-coco-composition
cargo build --workspace
cargo test --workspace
cargo run -p coco-host
```

## Results

- base exports command, group, service; private `secret` not exported.
- a selectively imports status and adds own command; re-exports base commands.
- b consumes grouped composition from base and adds own.
- host combines a and b; collision rejected; standalone root reuse works.

Blocked/out of scope: DI shared-service diamond, hooks, config, packaging metrics not implemented in this slice.
