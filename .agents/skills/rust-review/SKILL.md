---
name: rust-review
description: Review Rust diffs and pull requests in Coconsole for regressions in public APIs, macros, Cargo features, crate boundaries, and error behavior. Use for code review or an independent pre-merge review.
---

# Review Rust in Coconsole

1. Identify the exact revision, issue scope, accepted specification, and changed behavior. Read the local instructions and compare the change against the crate map and relevant ADRs. An experiment is evidence, not an approved design.
2. Trace callers and failure paths before judging style. Look for changed error types or precedence, unexpected panics or lost errors, new public entry points or dependencies, and code that appears harmless with defaults but breaks a minimal build. Check sync paths for accidental runtime dependencies and examples for unproven syntax.
3. Follow the affected entry point. On macros, consider visibility, conditional compilation, relative paths, and dependency aliases when relevant. On CLI behavior, check exit status, stdout and stderr separately; on startup, cancellation or cleanup, look for lost errors and changed ordering. Review feature and platform claims against the actual test matrix, not just the test names.
4. Report findings in severity order. For each finding give the path and line, the condition that triggers it, the observable impact, and a check or regression test that would settle it. Keep speculative advice separate. If there are no findings, say so and list what was not verified. Do not edit, approve, or merge as part of review unless asked.

Example: a default build passes after a new dependency is added. If the dependency also appears in the minimal facade, show the dependency path and identify the feature check that should catch it.
