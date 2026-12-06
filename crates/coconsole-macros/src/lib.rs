//! Shared procedural macro infrastructure; no public macros yet.

// 03.01 exercises the helpers from downstream fixtures; 03.02 wires the
// first production annotation. Do not export a temporary macro to test them.
#[expect(dead_code, reason = "first production caller belongs to stage 03.02")]
mod support;

#[expect(
    dead_code,
    reason = "descriptor and annotation callers follow stage 03.04"
)]
mod signature;

#[expect(dead_code, reason = "the public annotation is wired in stage 03.02")]
mod descriptor;
