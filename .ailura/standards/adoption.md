# Ailura standards adoption

The initial manual adoption uses [ailuracollective/standards at
`58c7f4bf8ed4aaac74ccae0611fa871a33120019`](https://github.com/ailuracollective/standards/tree/58c7f4bf8ed4aaac74ccae0611fa871a33120019).
The pinned source locates the contract and issue guide under `.ailura/standards/`
and no longer ships the upstream label manifest. Do not reintroduce the historical
`.github/CONTRACT.yml`, `.github/ISSUE_STANDARD.md`, or a hand-maintained label
manifest. The adoption manifest declares the desired configuration; there is
no generated lock for this manual adoption.

- Contract, issue guide, issue forms/config and organization conventions are
  verbatim copies. The PR forms retain their headings with
  Coconsole-appropriate verification prompts.
- CODEOWNERS uses the verified repository administrator as the catch-all.
  AGENTS.md is completed from the upstream template only for the current
  pre-implementation repository. Project-specific guidance remains in #10.
- Contribution policy uses the v2 action revision
  `644733f7193d4993ba8949c8fad11730585ed883` and the upstream type and approval
  inputs. It reads issue metadata and PR metadata and does not check out or
  run PR code. The triage job can only label incoming issues. The status
  comment override avoids providing a write credential to the PR job.
- GitHub runtime state is separate. Verify label provisioning, workflow
  availability, and branch enforcement on the remote; neither these files
  nor CODEOWNERS turn on branch protection. A maintainer must review issue
  #1 before setting `status:ready`, then validate policy on a non-draft PR
  once the policy and templates are available on the default branch.
- Rust CI, release/deploy workflows and AI job activation are not included.
