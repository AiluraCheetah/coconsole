# 01.12: Portable TOML persistence, Linux evidence first

Isolated PoC for [issue #34](https://github.com/ailuracollective/coconsole/issues/34). No production dependency, API or platform promise. The binary increments one typed field in a selected TOML file, never writes a merged effective configuration, and refuses other platforms.

## Protocol exercised

1. Open a stable sidecar lock (never unlink it), and acquire the advisory exclusive lock before reading.
2. Parse only the selected document. Validate the counter before staging an update. Edit the document tree and keep the value decoration and unknown keys.
3. Stage in the same directory, copy permission mode, and synchronize the staged file.
4. Replace the name with the staged file, then synchronize the directory before releasing the lock. Distinguish pre-commit failure from a committed update whose durability is uncertain.

The Linux prototype rejects symlinks in the final configuration and lock components using no-follow opens and rejects non-regular files. It assumes a trusted parent directory and cooperating writers using the same canonical pathname. Parent-component symlinks, external lock unlinking, hard-link aliases, hostile directory races, ACLs, extended attributes, ownership preservation and network filesystems need separate design/verification. Advisory locking does not protect against uncooperative external edits.

## Reproduce and observed evidence

From this directory on Linux, with the repository's pinned Rust 1.100.1:

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

All seven integration tests passed on Linux x86_64 (kernel 6.18.64; temporary files on tmpfs):

- Exact preservation of comments, spacing, unknown keys and mode bits in the fixture.
- Invalid syntax/type, invalid counter and overflow are rejected without mutating bytes or printing secret-bearing source text.
- Explicit writer-process environment injection never enters the saved TOML.
- Config and lock symlinks are rejected without changing their target.
- Forced failure before replacement leaves original bytes and cleans up staging; retry succeeds.
- Forced failure after replacement reports uncertain durability and does not claim rollback.
- Forty-eight child writer processes (12 batches of four) yield exactly 48 increments; sampled simultaneous readers observed complete parseable old/new documents. An eight-second per-batch deadline guards against lock deadlocks.

This is a local process/failure observation, not simulated power loss: tmpfs cannot demonstrate disk durability, and the two injected faults simulate boundaries rather than actual I/O failures. Test named-lock/replace/sync behavior on persistent Linux filesystems, Windows and macOS before claiming portability, with disk/full or denied writes, rename failures and separate durability/cancellation cases. The chosen APIs are [Rust file locking](https://doc.rust-lang.org/std/fs/struct.File.html#method.lock) and [NamedTempFile persistence](https://docs.rs/tempfile/latest/tempfile/struct.NamedTempFile.html#method.persist), not implementation commitments.
