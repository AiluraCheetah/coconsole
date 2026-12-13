# Configuration and environment

Source: [ADR-18–ADR-20](../../references/decisions.md#configuration).
See the [traceability index](README.md#adr-coverage) and
[POC-07](open-evidence.md#poc-07) and [POC-08](open-evidence.md#poc-08).

## SPEC-18

**Format and responsibility.** TOML is the sole official persistent config
format. Keep loading/merging, editing persisted sources, environment access
and path resolution separate. The loading/merging engine is `config`
0.15.27 behind a stamped-source wrapper owned by the configuration
crate ([ADR-33](../decisions/ADR-33.md), Accepted). Figment was
excluded by the maturity filter; a lightweight own merger remains
only as fallback if the ADR-33 verification fails.

### SPEC-19

**Effective configuration.** From highest to lowest precedence: explicit
overrides, environment, project, user, defaults. Merge tables recursively and
replace arrays, rather than concatenate them. Use typed configuration,
injectable environment access, native platform directories, and a declared
project-local path. Flag-to-config association is explicit. Optional dotenv
MUST be isolated from process-global environment changes. Its exact precedence
relative to other environment inputs is open; do not add an extra precedence
layer by inference.

### SPEC-20

**Persistence and secrets.** Edit only the selected persistent source; never
serialize the effective merged configuration back into it. Lock cross-process
read-modify-write operations and replace files atomically where supported.
Preserve comments, formatting and unknown fields. If the source is invalid,
report an error and leave it unchanged. Validate edits before saving. Redact
secrets from diagnostics and never persist environment-derived values by
accident. At the output boundary, a typed `Secret<T>` value reaching a handler
result, a preserved custom output, or an error source chain fails the invocation
(`general_failure`, exit 1) without emitting the value — in text mode and in the
structured machine document alike (SPEC-17, 06.16). Raw strings, `Display`-only
values not wrapped in `Secret`, and consumer writes bypassing the framework
output APIs are outside that typed guarantee. An external secret store is
optional. Platform-specific locking, replacement, durability and failure
behavior require evidence.
