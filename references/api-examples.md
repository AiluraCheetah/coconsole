# Illustrative API examples

Except where identified as implemented, these examples document target
ergonomics, not a released or compiled API. Attribute names and registration
contracts reflect approved choices where specified; exact signatures and
auxiliary methods require POCs.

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
let status = coconsole::Application::new("app").commands(commands).run();
~~~

Groups use ordinary Rust composition functions. There is no discovery or
second registration syntax. Registration/annotation naming syntax is
deferred; the [command hierarchy test](../crates/coconsole/tests/command_hierarchy.rs)
covers names and resolution separately.

## Arguments and services

Declare grouped fields with `#[derive(Args)]` and opt in at the handler with
`#[args]`. There is no parallel handwritten group binder API.

~~~rust
#[derive(Args)]
struct BuildArgs {
    #[arg]
    path: PathBuf,
    #[flag(short)]
    release: bool,
}

#[service]
fn builder(config: BuildConfig) -> BuildService {
    BuildService::new(config)
}

#[command]
fn build_project(
    #[args] args: BuildArgs,
    #[flag(short = 'j', default = 4)] jobs: usize,
    builder: BuildService,
    console: Console,
) -> Result<()> {
    builder.build(args.path, args.release, jobs)?;
    console.success("Build completed");
    Ok(())
}
~~~

Examples: myapp build ./project --release -j 8; myapp b ./project -r. Short flags are single characters. No implicit short aliases unless requested. Proposed grammar includes explicit aliases, defaults, repeatable Vec<T>, counters, enum values, negation, conflicts/requires, help and range/custom validation; exact option semantics need parser contract tests.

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

## Trait-based service consumption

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

## Structured returns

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

## Configuration and automation

~~~rust
#[command]
fn configure(#[flag] timeout: u64, store: ConfigStore<AppConfig>) -> Result<()> {
    store.update(Scope::User, |config| config.timeout = timeout)?;
    Ok(())
}
~~~

This edits the user source, not the merged effective config. Suggested reusable commands: config get/set/unset/list/path/edit/validate/reset/explain. These are proposals, not mandatory built-ins.

Proposed introspection examples: myapp schema; myapp schema project build. Actual command name reserved and finalized by POC. Metadata must describe public CLI inputs but exclude injected dependencies and secret values. Noninteractive, no-color, quiet, verbose, yes and dry-run are candidate opt-in flags; never advertise unsupported behavior. Dry-run and idempotence require explicit application guarantees, not inference.

## Persistent application

~~~rust
#[command]
async fn run_worker(worker: Worker, shutdown: Shutdown) -> Result<()> {
    worker.run(shutdown).await
}
~~~

The consumer owns the loop. Coconsole supplies optional cancellation and signal primitives; it is not a daemon supervisor, scheduler, queue engine or runtime.
