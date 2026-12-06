---
name: rust-verify
description: Verify Coconsole Rust changes and pull requests. Use before declaring a coding task complete, reproducing CI locally, or checking required GitHub jobs after a push.
---

# Verify Rust in Coconsole

1. Identify the scope and exact revision to verify. Read the root `AGENTS.md`, `docs/quality.md`, `docs/ci.md`, and the active workflows. Use the pinned development toolchain and the documented commands rather than a generic Rust checklist.
2. Run `git diff --check` and the applicable local format, Clippy, workspace build and test, minimal facade, and architecture checks as documented. Run focused regression tests too. A local pass does not establish behavior on an untested OS. For documentation-only changes, validate format and links relevant to the change, and check the runs that GitHub actually triggers.
3. Follow the repository's issue/PR policy for delivery. For delegated coding work, open a PR linked to its issue unless the maintainer explicitly requests a different delivery path. For an existing PR, confirm its current head SHA and observe the required checks for that SHA, including Rust CI and Contribution policy when applicable. A direct push does not produce a PR policy result. Do not merge unless explicitly authorized.
4. If a check fails, inspect the failing job, reproduce when possible, and fix the underlying problem within scope. After another push, verify checks again on the new SHA. Do not weaken tests or lints, change required checks, or report a previous head's success as current.
5. Report the PR or commit, what passed locally and remotely, and any skipped, pending, failed, or unavailable checks. Do not call the coding task complete while an applicable required check is not green. If permissions, external approvals, or infrastructure block progress, report the exact blocker and leave the task pending.

Example: the last push fixed Clippy, but GitHub only shows the previous head's run. Report the current head as pending until its own gate result appears.
