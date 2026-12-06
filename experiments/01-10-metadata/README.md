# 01.10: effective command metadata

Isolated CLI fixture for issue #32 and POC-06. With the pinned development
toolchain, run `cargo test --locked`, `cargo test --locked --no-default-features`,
and `cargo test --locked --all-features` here. Try
`cargo run --locked -- metadata-probe`,
`cargo run --locked --features schema -- schema-probe`,
`cargo run --locked -- completion-probe`, and
`cargo run --locked -- r --tag ok-first --tag ok-second`.
On Bash, run `bash verify-completion.sh` to check actual generated suggestions
for the name, alias, options and enum choices. The discovery names and the
independent metadata and schema versions are specimen data,
not approved CLI contracts; see [reproduced output](evidence.txt).

One effective descriptor feeds Clap, its help, Bash completion, basic JSON,
and optional JSON Schema. Use tests against actual parser outcomes rather
than independently maintaining snapshots; the declaration name would be
wrong after an override. The separate invocation-only fixture contains DI
and secret sentinels that consumer-facing emitters never receive. The discovery
path records zero business starts; invoking the handler records one. No Tokio
is linked into this fixture.

The schema describes a decoded input object, not the order of argv tokens.
Repeated tagged arguments have one value per occurrence and no overall maximum;
metadata distinguishes that from positional token counts. A custom closure
rejects some tags but the machine formats explicitly do not claim to enforce it.
Full schema is independently feature gated. The tests compare schema JSON
structure and parser constraints; they do not certify a generic schema validator,
other shells, or arbitrary Clap constraints.

Recommend a canonical effective command descriptor, backed by parser parity tests
and a claimed/unsupported constraint vocabulary. Real names, schema structure,
compatible migrations, output transport, reservation and collisions across
nested scopes remain open; this experiment does not implement or approve them.
