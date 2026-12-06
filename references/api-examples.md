# Illustrative API examples

Except where identified as implemented, these examples document target
ergonomics, not a released or compiled API. Attribute names and registration
contracts reflect approved choices where specified; exact signatures and
auxiliary methods require POCs.

## Root command

Composition is implemented; production parsing and dispatch are not:

~~~rust
use coconsole::{Application, RegistrationError, command};

#[command]
fn sum_values(#[arg] left: i32, #[arg] right: i32) -> i64 {
    i64::from(left) + i64::from(right)
}

fn main() -> Result<(), RegistrationError> {
    let app = Application::new("sum").root(sum_values::COMMAND)?;
    assert_eq!(app.name(), "sum");
    Ok(())
}
~~~

The [standalone fixture](../crates/coconsole/tests/standalone_root.rs) exercises
`sum 2 40` and `sum --help` at the parser-neutral boundary, not as production
shell commands. There is no synthetic `sum-values` subcommand, separate
application macro, or mandatory `console.rs`. The synchronous fixture does not
require Tokio.

## Multi-command composition

~~~rust
// src/console.rs
pub fn register(commands: &mut Commands) {
    commands.register(init::COMMAND);
    commands.register(build_project::COMMAND.name("build").alias("b"));
    commands.group("project", project::register);
}
~~~

A descriptor preserves the original function, so the function can be invoked directly in unit tests. Name priority is registration > annotation > inferred kebab-case. Groups are ordinary Rust composition functions, not a mandatory module framework.
The supported group call and nested route inspection are exercised by the
[03.11 fixture](../crates/coconsole/tests/command_hierarchy.rs). The
`.name(...).alias(...)` chain above is illustrative, not implemented by that slice.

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
