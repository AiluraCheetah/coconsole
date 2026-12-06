---
name: pr-delivery
description: Deliver a GitHub issue through a pull request. Use before accepting an issue for implementation, preparing a draft, or reporting that a pull request is ready for review.
---

# Deliver an issue through a pull request

## Gate the work before spending tokens

Read only enough of the destination's trusted policy and issue metadata to
identify the configured approval label and compare it with the current labels.
If the trusted policy cannot be read or does not unambiguously identify the
approval label, stop and report the missing configuration; never guess a label.
Also stop if the issue is closed, is still in review, lacks approval, has
contradictory statuses, or cannot be read. Report the blocker to a maintainer
before opening references, inspecting code, planning, implementing, or opening a
branch or PR. Do not apply a maintainer label on your own. Recheck if the task
resumes after a pause or before publishing.

## Materialize the task and prepare a draft

1. Read the destination instructions and the issue. For each normative
   reference, record the requirement it contributes. Treat background separately.
   Report an inaccessible required reference or material conflict as a blocker;
   don't guess at a missing requirement.
2. Follow the destination's current title, closing-reference, template, and
   label policy. Resolve these from the trusted base, not the PR head. If the
   repository provides a preflight command, use it and address all findings
   together. Do not change the issue's approval to make preflight pass.
3. Open or resume the exact head/base draft, explicitly link the issue, and
   apply the correct type label. Re-read the remote metadata before any
   transition out of draft. If writes fail, report the blocker and leave it
   in draft. Do not create a second PR to retry.

## Keep ownership until the current checks are resolved

When authorized, mark the draft ready only after verifying remote metadata,
passing the preflight if one is provided, and passing applicable checks that
run in draft. Do not wait in draft for checks that only run after the
transition. Marking a PR ready starts review; it does not complete delivery.

On GitHub's current head SHA, verify all checks that apply under the target
policy and workflows, including policy jobs that branch protection does not
require. Fix metadata failures in the PR and code or test failures in scope.
After another push, verify the new SHA. Do not report completion with a failed,
missing, pending, or inaccessible applicable check, an undetermined set of
applicable checks, or a skip without an explicit policy exception. A pass on an
older head does not count. Report the PR, the exact checked revision, and any
blocker. Do not merge without explicit authorization.
