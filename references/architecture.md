# Architecture and declarative API

## Approved contracts
Public component declaration/composition is 100% declarative; no parallel manual factory/adapter API. Ordinary Rust business logic and extension traits remain valid. Procedural macros are mandatory in the facade. JSON is enabled by default and removable. Explicit descriptor registration in console.rs is the composition mechanism; no mandatory discovery. Preserve original functions for direct calls/tests. Metadata static where possible, dynamic where necessary.

Workspace: coconsole (facade, Clap integration), coconsole-core (contracts, metadata, execution, errors), coconsole-container (DI), coconsole-macros (proc macros), coconsole-config (TOML/environment/persistence), coconsole-testing (isolated tests), coconsole-cli (scaffolding). Testing and tooling must not be normal runtime dependencies. Core must not depend on facade, Clap or Tokio; container must not depend on commands; config must not depend on parser. Avoid circular dependencies. Additional crates require justification.

## Commands
Ordinary sync/async functions, no generics, explicit borrowed dependency lifetimes or borrowed parameters initially. Reject unsafe handlers; methods/destructuring deferred as proposed limits. #[command] generates a descriptor while preserving the function. Effective name: registration override > attribute > inferred kebab-case. Optional aliases and one-character short flags. Commands handles registration; Console handles terminal interaction. Groups compose via ordinary registration functions. Single-purpose apps use a root command, no mandatory console.rs.

Illustrative target syntax (not compiled):
```rust
#[derive(Args)]
struct BuildArgs {
    #[arg] path: PathBuf,
    #[flag(short)] release: bool,
}
#[command]
fn build(#[args] args: BuildArgs, #[flag(short = 'j', default = 4)] jobs: usize,
         builder: BuildService, console: Console) -> Result<()> {
    builder.build(args.path, args.release, jobs)?;
    console.success("Build completed");
    Ok(())
}
fn register(commands: &mut Commands) {
    commands.register(build::COMMAND.name("build").alias("b"));
}
```
#[arg] positional; #[flag] option; #[args] grouped inputs; unannotated parameters injected. No bags or Inject<T>. Clap selected. Global flags accepted before/after subcommands; reject collisions across effective scope. Help/version built in, JSON according to feature, others opt-in. Proposed detailed grammar: bool switches, Option<T>, Vec<T>, defaults, count, negation, requires/conflicts, help; validate exact semantics in POC. Root/subcommand conflict behavior needs specification.

Canonical effective metadata drives parser, help, completion and machine introspection. Basic JSON metadata; optional JSON Schema. Describe known constraints and explicitly mark arbitrary validators not representable. Version schema independently. AI-facing contracts must match actual parsing.

## Features
Macros mandatory; default JSON. Optional async (Tokio), multithread, config, schema, dotenv, prompts, progress, tracing. Exact feature names/wiring and candidate libraries remain provisional. No TUI features. Check feature unification and actual dependency graphs. Generated code may require public-but-hidden technical contracts; this is not a supported manual API. Validate macro hygiene, renamed dependencies, visibility, cfg and reexports.
