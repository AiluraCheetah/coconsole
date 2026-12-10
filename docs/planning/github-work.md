# GitHub milestones and dependencies

The [master plan](../../plan/README.md) defines 12 public-alpha stages.
[GitHub milestones](https://github.com/ailuracollective/coconsole/milestones)
mirror stages 00–11 by ID and title, with no due dates. The eleven foundation
issues belong to [Stage 00: Project Foundation](https://github.com/ailuracollective/coconsole/milestone/1).
The next milestone is [Stage 01: Research & Proofs of Concept](https://github.com/ailuracollective/coconsole/milestone/2).

## Foundation mapping

The issue links and explicit prerequisites below preserve the stage-plan
mapping. A blocker is an issue that must be resolved, not simply a useful
parallel collaboration. Review the issue body and its GitHub Relationships
before beginning any open task. GitHub truncates the Relationships preview;
inspect the full list when verifying multiple blockers. The text links are
also the fallback if the native relationship editor or API is unavailable.

| Plan | Issue | Direct blockers |
| --- | --- | --- |
| 00.01 | [#1](https://github.com/ailuracollective/coconsole/issues/1) | None |
| 00.02 | [#2](https://github.com/ailuracollective/coconsole/issues/2) | [#1](https://github.com/ailuracollective/coconsole/issues/1) |
| 00.03 | [#3](https://github.com/ailuracollective/coconsole/issues/3) | [#2](https://github.com/ailuracollective/coconsole/issues/2) |
| 00.04 | [#7](https://github.com/ailuracollective/coconsole/issues/7) | [#4](https://github.com/ailuracollective/coconsole/issues/4), [#5](https://github.com/ailuracollective/coconsole/issues/5), [#6](https://github.com/ailuracollective/coconsole/issues/6) |
| 00.05 | [#4](https://github.com/ailuracollective/coconsole/issues/4) | [#2](https://github.com/ailuracollective/coconsole/issues/2) |
| 00.06 | [#5](https://github.com/ailuracollective/coconsole/issues/5) | [#1](https://github.com/ailuracollective/coconsole/issues/1) |
| 00.07 | [#6](https://github.com/ailuracollective/coconsole/issues/6) | [#1](https://github.com/ailuracollective/coconsole/issues/1) |
| 00.08 | [#8](https://github.com/ailuracollective/coconsole/issues/8) | [#4](https://github.com/ailuracollective/coconsole/issues/4), [#6](https://github.com/ailuracollective/coconsole/issues/6), [#7](https://github.com/ailuracollective/coconsole/issues/7) |
| 00.09 | [#9](https://github.com/ailuracollective/coconsole/issues/9) | [#1](https://github.com/ailuracollective/coconsole/issues/1), [#6](https://github.com/ailuracollective/coconsole/issues/6), [#7](https://github.com/ailuracollective/coconsole/issues/7), [#8](https://github.com/ailuracollective/coconsole/issues/8) |
| 00.10 | [#10](https://github.com/ailuracollective/coconsole/issues/10) | [#1](https://github.com/ailuracollective/coconsole/issues/1), [#2](https://github.com/ailuracollective/coconsole/issues/2), [#4](https://github.com/ailuracollective/coconsole/issues/4), [#6](https://github.com/ailuracollective/coconsole/issues/6), [#7](https://github.com/ailuracollective/coconsole/issues/7), [#8](https://github.com/ailuracollective/coconsole/issues/8) |
| 00.11 | [#11](https://github.com/ailuracollective/coconsole/issues/11) | [#1](https://github.com/ailuracollective/coconsole/issues/1) |

The foundation graph has no cycles. It imposes dependencies on implementation,
not blanket stage-wide blockers. In particular, 00.05, 00.06 and 00.07 must
precede the workspace work in 00.04.

## Creating and refining work

- Reuse an existing issue for its plan ID; do not open a duplicate. A parent
  issue describes one observable substage outcome. Split into subissues only
  when a slice has its own verifiable result, review boundary or true
  prerequisite. Keep the parent acceptance contract and distinguish
  coordination from actual blockers.
- Start the next milestone with reproducible spikes: one experiment per
  question, with a deliverable recorded in `experiments/` (see
  [`experiments/README.md`](../../experiments/README.md) for the closure format).
  Their code does not enter production by default; changes to contracts require
  the [ADR process](../decisions/change-process.md).
- Use the [organization issue guide](../../.ailura/standards/guides/issues.md).
  New spikes enter review with an appropriate complexity classification, not
  `status:ready` or `ai:trigger`. Do not retroactively approve a closed issue
  solely to normalize its historical review state.
- Open later production work only after relevant POCs supply evidence. Keep
  post-MVP ideas in [the plan](../../plan/post-mvp.md), with no implied date.
