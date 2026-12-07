# Configuration, environment and terminal contracts

## Configuration
TOML only for official persistent configuration. Typed configuration and injectable Environment. ConfigLoader loads/merges; ConfigStore<T> edits persisted source, never writes effective merged config; AppPaths resolves native platform directories. Precedence high to low: explicit overrides, environment, project, user, defaults. Explicit flag-to-config association only. Merge tables recursively, replace arrays. Native directories and declared project path. Optional isolated dotenv loading; do not mutate process-global environment. Decide dotenv precedence precisely during specification.

Write atomically where possible, lock across processes for read-modify-write, preserve comments/format/unknown fields, reject invalid files without modifying them. Redact secrets, optional external secret storage; never accidentally persist environment secrets. Validate before saving. Consider file permissions, symlinks, durability and platform differences in POC.

Figment versus lightweight own composition engine remains undecided pending equivalent benchmarks. Serde/TOML/toml_edit are candidates; persistence separate regardless of engine. Earlier alternatives config/confique, JSON/YAML formats are not selected.
Potential reusable commands (proposals): config get/set/unset/list/path/edit/validate/reset/explain; explain provenance without exposing secrets. AppPaths candidates: config/data/cache/state/runtime/logs/temp.

## Console and results
Console facade delegates to Input, Output, optional Prompt and Progress. No full-screen TUI. Return (), String, ExitCode, Result<T,E> for compatible types. Custom CommandOutput trait, optional derive, JSON gated by feature; avoid mandatory Serialize/Display and overlapping blanket impls. Explicit output also supported.
Success JSON is direct data, no mandatory envelope. stdout primary result, stderr diagnostics and structured errors, stdin input. Auxiliary messages redirected or suppressed in JSON mode. Exit codes 0 success, 1 general failure, 2 invalid usage, custom codes allowed. Panics not business errors.
Open issue: stderr text mixed with JSON errors breaks whole-stream parsing; strict machine framing/suppression must be specified. Framework cannot guarantee valid JSON if consumers bypass its output APIs. Define unit/ExitCode output, error shape, parse errors, partial output, broken pipes and noninteractive behavior.

## Optional prompting

Interactive prompting is optional. Inquire is the sole official provider; third parties may implement the public, provider-neutral PromptProvider extension contract without depending on Clap or Inquire. The application composition root is the sole declarative registration point (including standalone root applications). At most one provider is selected and instantiated per application before execution; its identity is immutable for the application's lifetime. No command/group overrides, DI replacements, hooks, flags, environment/config switches, runtime setters or fallback providers. Isolated tests may compose a different application root, never replace a running provider. Contracts must be usable without pulling Inquire into the dependency graph. Validate capabilities before execution and reject duplicate registrations. Exact feature names, signatures and construction mechanics require evidence; no parallel manual registration API.
The core owns input resolution, validation, noninteractive policy and typed conversion; providers render prompts, capture responses and normalize cancellation/errors. Provider-specific configuration belongs to root composition. No TUI.
