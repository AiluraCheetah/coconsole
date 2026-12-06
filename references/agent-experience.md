# Human and agent experience

## Approved direction

AI-friendly is a core product principle, not a requirement to bundle an AI model or SDK. Coconsole should be easy for agents to develop with and for agents to operate. The same effective command metadata drives actual parsing, human help, completion and machine-readable introspection. Basic metadata in JSON is supported when JSON is enabled; full JSON Schema is an additional feature. Machine schema has explicit independent versioning.

Only user-provided CLI inputs are exposed as input schema properties. Internal dependency types, secret values and implementation details are not exposed. Unknown or arbitrary validation constraints must be marked as not formally representable rather than claimed as schema guarantees. Contract tests must compare introspection against actual parser behavior.

## Candidate machine-facing contract

Illustrative shape, not final schema or CLI syntax:

~~~json
{
  "schema_version": "1.0",
  "command": "deploy",
  "description": "Deploy a project",
  "input_schema": {
    "type": "object",
    "properties": {
      "project": {"type": "string"},
      "environment": {"type": "string", "default": "production"},
      "force": {"type": "boolean", "default": false}
    },
    "required": ["project"]
  },
  "cli": {
    "positionals": ["project"],
    "flags": {"environment": "--environment", "force": "--force"}
  }
}
~~~

The effective name (including registration overrides), actual flag names, aliases, types, defaults, cardinality, required fields and known conflicts must agree with execution. Schema generation must not construct business services or start Tokio. Proposed discovery invocations: myapp schema; myapp schema deploy. Exact reserved command names remain to be specified.

## I/O and recoverability

Success JSON is direct data on stdout. Structured errors go to stderr and failures have nonzero exit codes. Example proposed error shape: {"error":{"code":"PROJECT_NOT_INITIALIZED","message":"The project has not been initialized."}}. Stable codes, retryable hints and remediation commands were discussed as candidate extensions, not mandatory approved fields. Remediation must not imply authorization or unconditional safety.

A strict machine framing policy for stderr remains open: plain auxiliary diagnostics and JSON errors must not produce an ambiguous machine stream. Noninteractive operations must not hang waiting for human input. Proposed opt-in flags: --non-interactive, --quiet, --verbose, --no-color, --yes, --dry-run. No flag is automatically promised by all apps; dry-run must correspond to a genuine no-effect path, and --yes must not bypass authorization. Help/version are built in and JSON depends on feature.

Candidate semantic metadata: read/write/destructive effect, idempotence, interactive requirements, dry-run support, confirmation, deprecation. These are developer assertions, not facts a procedural macro can infer from arbitrary code. Unspecified values should remain unknown. Defer exact representation until use cases justify it.

## Agent-friendly development

Provide consistent project conventions, English Rustdoc and guides, canonical compiled examples, actionable diagnostics, deterministic scaffolding, tests for macro failures and commands, and architecture checks where useful. Generated AGENTS.md and official agent skills are candidate tooling. Avoid making agents learn a second manual component API.

Candidate scaffolding invocations: coconsole new myapp; coconsole make:command; make:service; make:singleton; make:test; check. The generator belongs to the tooling crate, not generated application dependencies. Exact names and file update rules are provisional; never overwrite user modifications silently.

## Deferred extensions

- Generate skills from canonical metadata (SKILL.md plus references/commands.md, schema.json, errors.md and examples.md), using progressive disclosure to reduce token consumption.
- Optional MCP adapter, potentially myapp mcp serve; same command registry and validation/execution permissions. No duplicated business logic, no mandatory server or MCP dependency.
- Additional transport adapters such as JSON-RPC only if concrete demand exists.

Agent CLI Guidelines, CLI Spec, Command Line Interface Guidelines and JSON Schema were research candidates; no formal compliance is claimed. See [prior art](prior-art.md) for pointers.
