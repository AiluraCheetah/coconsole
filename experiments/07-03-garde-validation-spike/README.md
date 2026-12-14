# 07.03 garde validation spike

Timeboxed evidence for the validation-engine decision in
substages 07.03/07.12: our hand-rolled `coconsole-validation`
rules vs reusing an existing crate. Raw outputs:
[probe-results.txt](probe-results.txt). Probe crate:
`coconsole-poc-garde-validation` (standalone workspace,
`garde = "=0.23.0"`, `default-features = false`, no derive).

## Question

Can `garde` serve as the rule engine under our own
`#[validate(...)]` macro — manual `Validate` impls calling
garde rules, first `Report` entry mapped to our single-error
shape — without garde's derive, a regex/url/serde dependency
tree, value leakage, or an MSRV above the consumer gate (1.91)?

## Method

Hand-written `Validate::validate_into` impls for a nested
`App { db: Db, name, token }` exactly in the shape a proc-macro
would generate: `parent().join("db")` closures for nesting,
direct rule calls (`length::chars::apply`,
`length::simple::apply`, `range::apply`), an adapter mapping
`Report`'s first `(Path, Error)` to `{field, message}`, and
tests for paths, redaction (sentinel secret), and char/byte
semantics. Built on the pinned dev toolchain and with
`cargo +1.91 test`.

## Findings

1. **Rules without the derive: yes.** `apply` functions are
   public and stable enough to call directly; no
   `garde_derive` in the tree. Range bounds are
   `(Option<min>, Option<max>)`; `Bounds` covers `f64` as well
   as integers (probe test), so decimal fields work.
2. **Nested canonical paths: yes.** Manual `parent().join`
   closures produce `db.port`, identical to what our flatten
   semantics produce today.
3. **Report mapping: yes.** `Report::iter()` yields
   `(Path, Error)` in insertion order; `Path` displays dotted,
   `Error::message()` is the static rule message. First-error
   extraction is a three-line adapter.
4. **Redaction: yes.** A sentinel secret in a failing field
   appears neither in the mapped first error nor in
   `Report`'s `Display`. Garde messages carry limits, not
   values.
5. **Length semantics: selectable.** `simple` counts bytes
   for `String` (6 for "héllo"); `chars` counts scalars (5) —
   our current semantics, available explicitly.
6. **Dependency tree: minimal.** `garde` + `compact_str` +
   `smallvec` (and their tiny utils); no regex/url/serde/phone
   without opt-in features.
7. **MSRV: passes.** Garde declares `rust-version 1.87`
   (crates.io API) and the probe builds and tests green under
   the real `1.91` toolchain.

Not probed: garde's `custom` rule API (unnecessary — the
`Validator` contract in `coconsole-validation` is ours by
design) and garde's derive (deliberately unused; our macro
generates the impls).

## Recommendation

**Adopt garde as the engine inside `coconsole-validation`**
(pinned `=0.23.0`, `default-features = false`), keeping our
own `#[validate(...)]` grammar, `Validator` contract, and
`ValidationError` mapping. Risks accepted: garde is pre-1.0
(0.x API churn — pin exact version like other workspace
deps), and `Report` internals beyond `iter()`/`message()`
stay unrelied-upon. The alternative (the `validator` crate)
offers the literal `#[validate(...)]` derive but a
map-shaped, value-interpolating error model that conflicts
with SPEC-20 redaction.
