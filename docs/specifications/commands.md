# Declarative composition and commands

Source: [ADR-01–ADR-07](../../references/decisions.md#api-and-composition).
The [traceability index](README.md#adr-coverage) maps each requirement to its plan
substage. Parser and macro evidence is tracked in [POC-01](open-evidence.md#poc-01).

### SPEC-01

**Declarative-only public component API.** Public component declarations and
composition MUST use the declarative model. The framework MUST NOT expose a
parallel manual public component API or allow public manual factory
registration. Ordinary Rust business logic, calls to consumer methods and
extension traits remain supported. Public-but-hidden technical contracts MAY
exist for generated code; they MUST NOT be documented as alternative
handwritten component interfaces.

### SPEC-02

**Functions and descriptors.** Annotated functions MUST remain callable as
ordinary functions. Generate descriptors and register them explicitly in
`console.rs` for standard multi-command composition. Command groups are
composed explicitly, not discovered by scanning or mandatory auto-registration.
`Commands` is the registration surface; `Console` is the I/O facade and MUST
NOT double as the registry.

### SPEC-03

**Effective names.** Resolve command names in this order: registration override,
explicit annotation, inferred kebab-case function name. Aliases are optional.
The effective name and any declared aliases MUST be used consistently by
parsing, help and introspection.

Overridden spellings are not implicit aliases. Check effective names and
explicit aliases for duplicates within the same command scope before lookup.
Independent scopes may reuse a spelling.

### SPEC-04

**Parameter sources.** Treat `#[arg]` as a positional input, `#[flag]` as a named
option, and `#[args]` as an explicit grouped-input declaration. Support direct
parameters and grouped structs. Unannotated parameters are injected, not
inferred CLI inputs. Do not require a parameter bag, including a partial bag,
or an `Inject<T>` wrapper.

### SPEC-05

**Root command.** Support an application with one root command and no
subcommands, without requiring a `console.rs` file. Coexistence rules for root
input and subcommands are not specified by this requirement.

### SPEC-06

**Signature boundary.** Initially support ordinary synchronous and asynchronous
functions without generics or borrowed dependency parameters. Borrowed
injection (including explicit dependency lifetimes) is not supported; unsafe
handlers are outside the supported contract. Methods and destructured
parameters are outside the initial guaranteed surface. Do not infer blanket
`Send`, `Sync` or `'static` requirements from storage candidates. Metadata
SHOULD be static where possible, with dynamic composition where necessary.

### SPEC-07

**Parser and options.** Use Clap. Optional short flags MUST be single-character.
Global flags MUST work before and after subcommands. Reject name/alias/flag
collisions in the effective scope; do not silently shadow an input. Help and
version are built in. JSON options are available according to the JSON
capability. Other common automation/terminal flags are opt-in, not universally
promised. See [POC-01](open-evidence.md#poc-01) for the exact option grammar and
reserved names.

For the initial named-option slice, `#[flag(short = 'j')]` supplies one
explicit short spelling; omitting it MUST NOT infer one. A primitive
`bool` flag is a switch: present means `true`, absent means `false`, and
it does not accept a value. A required value-bearing option consumes one
value through either spelling. Counts, negation, and further aliases are
not defined by this slice.

For a scalar value-taking named option, an explicit value takes precedence
over a declared default. Missing or invalid explicit values are usage
errors, not a reason to fall back. Requirements and conflicts use explicit
occurrences of canonical option names, including declared short spellings
resolved to those names. A default neither activates nor fulfills a
requirement and does not cause a conflict. Validate the relations before
invocation. Validate typed defaults and reject direct require/conflict
contradictions before consulting invocation values. Custom validation remains marked as not representable when
machine metadata cannot express it. Attribute syntax for these rules and
production Clap wiring are outside this slice.

**Illustrative Rust (uncompiled; not a finalized signature or API):**

```rust
#[command]
fn greet(#[arg] name: String, console: Console) -> String {
    format!("Hello, {name}!")
}
```

Only the parameter-source distinction and compatible return form are normative
here. This snippet does not specify how to register a descriptor or import
types; see the [illustrative reference examples](../../references/api-examples.md).
