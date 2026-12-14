# 07.03 validator 0.21.0 compatibility probe

Timeboxed evidence: is coconsole compatible with the
`validator` crate 0.21.0 (the other candidate from the garde
spike investigation)? Raw outputs: [probe-results.txt](probe-results.txt).
Probe crate: `coconsole-poc-validator-compat` (standalone,
`validator = "=0.21.0"`, `default-features = false`,
`features = ["derive"]`, plus path deps on the workspace
facade and config crates).

## Question

Can a struct derive both coconsole's `Config` and validator's
`Validate` (with `#[config(...)]` and `#[validate(...)]`
attributes side by side), and can validator's errors be
mapped to our single-error, value-free shape?

## Findings

1. **Mechanical coexistence: yes.** Both derives compile on
   the same structs, `#[config(flatten)]` metadata is
   unaffected by `#[validate(...)]` attributes, and nested
   validator errors nest as `Struct(Box<ValidationErrors>)`
   under key `db`, which a recursive adapter flattens to
   `db.port`.
2. **Method-name collision: yes.** `app.validate()` is
   ambiguous (E0034) between our `Config::validate` and
   `validator::Validate::validate` whenever both traits are
   in scope; every call site must fully qualify.
3. **Redaction: fails by design.** Validator automatically
   records the failing value in `params`, and its `Display`
   renders it:
   `token: Validation error: token_too_short [{…"value": String("SENTINEL…")}]`.
   A code-only adapter (message = `code` fallback, never
   `Display`, never `params`) can stay clean, but the
   guarantee becomes convention instead of structure —
   against SPEC-20's redacted-by-construction requirement.
   Garde's messages carry bounds only (verified sentinel
   absence including `Display` in the garde spike).
4. **Dependency tree: heavy and non-optional.** validator
   0.21.0 depends on `idna`, `regex`, `serde`,
   `serde_derive`, `serde_json`, and `url` unconditionally
   (crates.io API); the resolved tree pulls the ICU4X stack
   via idna. There is no minimal-feature configuration.
   Garde with `default-features = false` is garde +
   compact_str + smallvec.
5. **MSRV: passes.** Declared `rust-version 1.88`; the probe
   builds and tests green under the real `1.91` toolchain.
   License MIT; latest release 2026-07.

## Recommendation

**Compatible mechanically, incompatible in spirit — do not
adopt.** The collision on `validate()`, the value-carrying
error model, and the non-optional heavy tree all cut against
this workspace's contracts, while garde (already adopted as
the engine in `coconsole-validation`) provides the same rule
vocabulary with a redacted-by-construction error shape. If
the literal `#[validate(...)]` derive spelling were ever
mandated, the only safe shape is a code-only adapter that
never touches `Display`/`params` — recorded here so that
choice is never made by accident.
