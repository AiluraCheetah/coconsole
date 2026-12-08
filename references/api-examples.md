# Coconsole API examples

The first three sections describe the supported minimal synchronous facade.
The remaining sections are future designs, not executable examples or promises
about final syntax.

## Root command

The minimum synchronous root runs directly from process arguments. Its
annotated handler remains an ordinary Rust function:

~~~rust
use std::process::ExitCode;
use coconsole::{Application, RegistrationError, command};

#[command]
fn sum_values(#[arg] left: u32, #[arg] right: u32) -> String {
    format!("{}\n", u64::from(left) + u64::from(right))
}

fn main() -> Result<ExitCode, RegistrationError> {
    Ok(Application::new("sum")
        .version(env!("CARGO_PKG_VERSION"))
        .root(sum_values::COMMAND)?
        .run())
}
~~~

The [downstream executable fixture](../crates/coconsole/tests/fixtures/executable)
runs both a standalone root and a nested command tree, without Tokio. From
the workspace root:

~~~sh
manifest=crates/coconsole/tests/fixtures/executable/Cargo.toml
cargo run --locked --manifest-path "$manifest" --bin fixture-root -- 19 23
cargo run --locked --manifest-path "$manifest" --bin fixture-root -- bad 23
cargo run --locked --manifest-path "$manifest" --bin fixture-nested -- project ci build linux
cargo run --locked --manifest-path "$manifest" --bin fixture-nested -- help project ci build
cargo test -p coconsole --test executable_facade --locked
~~~

The valid root prints `42` and exits 0; invalid root input reports a usage
error only on stderr and exits 2. The nested command defaults to
`linux:debug` and uses `linux:release` with `--release` or `-r`.
The executable test also checks version output and explicit exit status.
No synthetic handler token, separate app macro, or root `console.rs` is
needed.

## Multi-command composition

A multi-command binary runs a validated tree from explicit registration. For
example, after declaring the handlers with `#[command]`:

~~~rust
// src/console.rs
pub fn register(commands: &mut coconsole::Commands) {
    commands.group("project", |commands| {
        commands.register(super::build::COMMAND);
    });
}

// src/main.rs
let commands = coconsole::Commands::compose(console::register)?;
let status = coconsole::Application::new("app").commands(commands)?.run();
~~~

Groups use ordinary Rust composition functions. There is no discovery or
second registration syntax. For a named command, `#[command(name = "deploy",
aliases = ["ship"])]` declares the explicit spelling and alias. To reuse the command under a different name, declare
`#[command(reuse = deploy_project, name = "release")] struct Release;` in
`console.rs` and call `commands.register(Release::COMMAND)`. The same registry
uses `release` instead of `deploy`; `ship` remains an alias. The suppressed
spellings are not implicit aliases.

## Grouped arguments and flags (supported)

This is the build handler from the
[nested executable fixture](../crates/coconsole/tests/fixtures/executable/src/bin/nested/main.rs).
Use `#[derive(Args)]` and `#[args]` together; short flags are opt-in and require
a single ASCII letter or digit, written as a character literal.

~~~rust
use coconsole::{Args, command};

#[derive(Args)]
struct BuildInputs {
    #[arg]
    target: String,
    #[flag(short = 'r')]
    release: bool,
}

#[command]
fn build(#[args] input: BuildInputs) -> String {
    let mode = if input.release { "release" } else { "debug" };
    format!("{}:{mode}\n", input.target)
}
~~~

Run either spelling from the workspace root; both print `linux:release`
and exit 0:

~~~sh
manifest=crates/coconsole/tests/fixtures/executable/Cargo.toml
cargo run --locked --manifest-path "$manifest" --bin fixture-nested -- project ci build linux --release
cargo run --locked --manifest-path "$manifest" --bin fixture-nested -- project ci build linux -r
~~~

## Defaults and services (future)

`#[flag(default = 4)]` on a value flag declares its default literal: omission
binds the parsed default, and an explicit value overrides it. `Option<T>`
value flags are optional and bind `None` when omitted. Flag relations are
declared with `#[flag(conflicts = ["format"], requires = ["target"])]` and
validated before the handler runs. Do not assume that `b` aliases `build`
without an explicit command or group alias (`group_with_aliases` for manual
registration). Bare `#[flag(short)]` is not supported; use an explicit
character as shown above. Service declarations and injection below illustrate
the target design only.

~~~rust
#[singleton]
async fn database(config: DatabaseConfig) -> Result<Database> {
    Database::connect(config).await
}

#[command]
async fn migrate(database: Arc<Database>) -> Result<()> {
    database.migrate().await
}
~~~

Services are explicitly composed by generated descriptors (illustrative: services.register(database::SERVICE)). No manual factories. A sync command cannot request the async database constructor, directly or transitively.

## Trait-based service consumption (future)

~~~rust
trait Storage: Send + Sync {
    fn save(&self, bytes: &[u8]) -> Result<()>;
}

#[command]
fn save(#[arg] content: String, storage: Arc<dyn Storage>) -> Result<()> {
    storage.save(content.as_bytes())
}
~~~

The exact declarative binding syntax remains a POC item. Do not silently clone a singleton into an owned service.

## Structured returns (future)

~~~rust
#[derive(CommandOutput)]
struct Status {
    running: bool,
    version: String,
}

#[command]
fn status(project: ProjectService) -> Result<Status> {
    project.status()
}
~~~

myapp status --json should emit direct data on stdout, e.g. {"running":true,"version":"0.1.0"}. No success envelope. A structured error is emitted on stderr with a nonzero exit status; framing for auxiliary diagnostics is pending.

## Configuration and automation (future)

~~~rust
#[command]
fn configure(#[flag] timeout: u64, store: ConfigStore<AppConfig>) -> Result<()> {
    store.update(Scope::User, |config| config.timeout = timeout)?;
    Ok(())
}
~~~

This edits the user source, not the merged effective config. Suggested reusable commands: config get/set/unset/list/path/edit/validate/reset/explain. These are proposals, not mandatory built-ins.

Proposed introspection examples: myapp schema; myapp schema project build. Actual command name reserved and finalized by POC. Metadata must describe public CLI inputs but exclude injected dependencies and secret values. Noninteractive, no-color, quiet, verbose, yes and dry-run are candidate opt-in flags; never advertise unsupported behavior. Dry-run and idempotence require explicit application guarantees, not inference.

## Persistent application (future)

~~~rust
#[command]
async fn run_worker(worker: Worker, shutdown: Shutdown) -> Result<()> {
    worker.run(shutdown).await
}
~~~

The consumer owns the loop. Coconsole supplies optional cancellation and signal primitives; it is not a daemon supervisor, scheduler, queue engine or runtime.
