"""Exercise the private macro helpers via isolated downstream Cargo builds."""

from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

TESTS = Path(__file__).resolve().parent
ROOT = TESTS.parents[2]
CARGO = os.environ.get("CARGO", "cargo")


def run_case(directory, target, alias, source, *, errors=None, features=None, extra_deps=""):
    directory.mkdir()
    shutil.copyfile(ROOT / "Cargo.lock", directory / "Cargo.lock")
    (directory / "main.rs").write_bytes((TESTS / "fixtures" / source).read_bytes())
    features_dep = f", features = {json.dumps(features)}" if features else ""
    core_dep = ""
    if source.startswith("descriptor"):
        core = json.dumps((ROOT / "crates/coconsole-core").as_posix())
        core_dep = f"coconsole-core = {{ path = {core} }}"
    (directory / "Cargo.toml").write_text(
        f"""[package]
name = "macro-fixture"
version = "0.0.0"
edition = "2024"

[[bin]]
name = "macro-fixture"
path = "main.rs"

[dependencies]
{alias} = {{ package = "coconsole", path = {json.dumps((ROOT / "crates/coconsole").as_posix())}, default-features = false{features_dep} }}
coconsole-macro-probe = {{ path = {json.dumps((TESTS / "fixtures/probe").as_posix())} }}
{extra_deps}{core_dep}
""",
        encoding="utf-8",
    )
    command = [CARGO, "check" if errors else "run", "--offline", "--target-dir", str(target)]
    if errors:
        command.append("--message-format=json")
    result = subprocess.run(command, cwd=directory, capture_output=True, text=True, check=False)
    if not errors and result.returncode == 0:
        return
    if errors and result.returncode != 0:
        diagnostics = [
            msg["message"]
            for line in result.stdout.splitlines()
            if line.startswith("{")
            and (msg := json.loads(line)).get("reason") == "compiler-message"
            and msg["message"]["level"] == "error"
        ]
        observed = []
        data = (directory / "main.rs").read_bytes()
        for error in diagnostics:
            primary = [span for span in error["spans"] if span["is_primary"]]
            if len(primary) != 1:
                continue
            span = primary[0]
            # Const evaluation reports its primary span inside core's panic
            # macro; follow expansion spans to the actual declaration.
            while Path(span["file_name"]).name != "main.rs" and span.get("expansion"):
                span = span["expansion"]["span"]
            if Path(span["file_name"]).name == "main.rs":
                observed.append((
                    error["message"],
                    span["line_start"],
                    data[span["byte_start"]:span["byte_end"]],
                ))
        if len(diagnostics) == len(errors) and Counter(observed) == Counter(errors):
            return
    raise SystemExit(f"{directory.name} did not match expectations:\n{result.stdout}\n{result.stderr}")


def main():
    with tempfile.TemporaryDirectory(prefix="coconsole-macros-") as work:
        work = Path(work)
        for alias in ("coconsole", "renamed"):
            run_case(work / alias, work / "target", alias, "consumer.rs")
        run_case(work / "invalid", work / "target", "renamed", "unsupported.rs", errors={
            ("unsupported probe option", 4, b'rejected = "value"'),
        })
        run_case(work / "cli-migration", work / "target", "renamed_facade", "cli-migration.rs",
                 errors={
                     ("#[console] was renamed to #[cli]; replace #[console(globals = FlagGroup)] with #[cli(globals = FlagGroup)]",
                      3, b"#[console(globals = Missing)]"),
                 })
        run_case(work / "signature", work / "target", "renamed", "signature.rs")
        run_case(work / "invalid-signatures", work / "target", "renamed", "invalid-signatures.rs",
                 errors={
            ("command handlers cannot declare generic parameters", 5, b"<T>"),
            ("borrowed command injection is unsupported; use an owned service type", 9, b"(&'static u32)"),
            ("command handlers cannot be unsafe", 13, b"unsafe"),
            ("use a named command parameter without destructuring", 17, b"(a, b)"),
            ("use only one input marker per command parameter", 21, b"#[flag]"),
            ("command signatures need an explicit type; opaque, inferred and macro types are unsupported", 25, b"impl Sized"),
        })
        run_case(work / "descriptor", work / "target", "renamed_facade", "descriptor.rs")
        run_case(
            work / "descriptor-collision", work / "target", "renamed_facade",
            "descriptor-collision.rs",
            errors={("the name `descriptor` is defined multiple times", 7, b"fn descriptor()")},
        )
        run_case(work / "descriptor-hooks", work / "target", "renamed_facade", "descriptor-hooks.rs")
        run_case(work / "hook-adapters", work / "target", "renamed_facade", "hook-adapters.rs")
        run_case(
            work / "invalid-hooks", work / "target", "renamed_facade", "invalid-hooks.rs",
            errors={
                ("lifecycle hooks cannot declare generic parameters", 4, b"<T>"),
                ("borrowed hook parameters are unsupported; use an owned parameter type", 9, b"&u32"),
                ("lifecycle hooks cannot be unsafe", 14, b"unsafe"),
                ("lifecycle hooks do not accept command input markers; declare only owned hook parameters", 19, b"#[flag]"),
                ("lifecycle hooks must return Result<(), CommandError>", 24, b"u32"),
                ("lifecycle hooks must return Result<(), CommandError>", 27, b"String"),
                ("lifecycle hooks cannot declare an explicit ABI", 32, b'extern "C"'),
                ("#[before] does not accept options", 36, b"extra"),
                ("lifecycle hooks may have only one #[before], #[after], #[finally], or #[command] activation", 42, b"#[after]"),
                ("use a named hook parameter without destructuring", 48, b"(a, b)"),
                ("lifecycle hooks cannot take a self receiver", 54, b"self"),
                ("#[finally] requires a hook function", 59, b"pub struct NotAFunction;"),
                ("a command handler may have only one #[command], #[before], #[after], or #[finally] activation", 62, b"#[before]"),
                ("borrowed hook parameters are unsupported; use an owned parameter type", 68, b"&renamed_facade::ExecutionContext"),
                ("lifecycle hooks must return Result<(), CommandError>", 74, b"Result<(), String>"),
                ("lifecycle hooks must return Result<(), CommandError>", 79, b"Result<u8, CommandError>"),
                ("lifecycle hooks must return Result<(), CommandError>", 85, b"Result<(), Alias>"),
                ("lifecycle hooks need an explicit type; opaque, inferred and macro types are unsupported", 90, b"_"),
                ("lifecycle hooks cannot have a where clause", 97, b"where\n    u32: Sized,"),
                ("lifecycle hooks cannot be const functions", 104, b"const"),
                ("conditional hook parameters are not supported", 109, b"#[cfg(any())]"),
                ("lifecycle hooks may have only one #[before], #[after], #[finally], or #[command] activation", 115, b"#[before]"),
                ("lifecycle hooks cannot be variadic", 121, b"values: ..."),
                ("shared dependencies must use std::sync::Arc, alloc::sync::Arc, sync::Arc, or Arc (an alias of std::sync::Arc); other spellings are unsupported", 126, b"Arc"),
            },
        )
        run_case(
            work / "hook-gates", work / "target", "renamed_facade", "hook-gates.rs",
            errors={
                ("cannot find function `disabled` in this scope", 28, b"disabled"),
                ("cannot find module or crate `disabled` in this scope", 29, b"disabled"),
                ("cannot find function `disabled_nested` in this scope", 30, b"disabled_nested"),
                ("cannot find module or crate `disabled_nested` in this scope", 31, b"disabled_nested"),
                ("module `private` is private", 32, b"private"),
            },
        )
        run_case(work / "command", work / "target", "renamed_facade", "command.rs")
        run_case(work / "service", work / "target", "renamed_facade", "service.rs")
        run_case(work / "singleton", work / "target", "renamed_facade", "singleton.rs")
        run_case(
            work / "invalid-singleton", work / "target", "renamed_facade",
            "invalid-singleton.rs",
            errors={
                ("service constructors cannot declare generic parameters", 6, b"<T>"),
                ("borrowed service dependencies are unsupported; use an owned dependency type", 10, b"&Dep"),
                ("use a named service dependency without destructuring", 15, b"(a, b)"),
                ("service constructors do not accept command input markers; declare only service dependencies", 19, b"#[arg]"),
                ("service constructors cannot be unsafe", 23, b"unsafe"),
                ("service constructors need an explicit type; opaque, inferred and macro types are unsupported", 27, b"impl Sized"),
                ("use #[singleton(bind(key = dyn Trait))]", 31, b"options"),
                ("#[singleton] requires a constructor function", 35, b"struct NotAFunction;"),
                ("service constructors may have only one #[service] or #[singleton] activation", 39, b"#[service]"),
                ("service constructors may have only one #[service] or #[singleton] activation", 44, b"#[singleton]"),
            },
        )
        run_case(work / "service-visibility", work / "target", "renamed_facade", "service-visibility.rs")
        run_case(work / "service-names", work / "target", "renamed_facade", "service-names.rs")
        run_case(
            work / "invalid-service", work / "target", "renamed_facade",
            "invalid-service.rs",
            errors={
                ("service constructors cannot declare generic parameters", 7, b"<T>"),
                ("borrowed service dependencies are unsupported; use an owned dependency type", 12, b"&Dep"),
                ("service constructors cannot be unsafe", 17, b"unsafe"),
                ("use a named service dependency without destructuring", 22, b"(a, b)"),
                ("service constructors do not accept command input markers; declare only service dependencies", 28, b"#[arg]"),
                ("service constructors need an explicit type; opaque, inferred and macro types are unsupported", 33, b"impl Sized"),
                ("#[service] does not accept options", 38, b"named"),
                ("#[service] requires a constructor function", 43, b"struct NotAFunction;"),
                ("service constructors cannot declare an explicit ABI", 46, b'extern "C"'),
                ("conditional service dependency parameters are not supported", 51, b"#[cfg(any())]"),
                ("service constructors need an explicit type; opaque, inferred and macro types are unsupported", 56, b"impl Sized"),
            },
        )
        run_case(
            work / "command-gates", work / "target", "renamed_facade", "command-gates.rs",
            errors={
                ("cannot find function `disabled` in this scope", 21, b"disabled"),
                ("cannot find module or crate `disabled` in this scope", 22, b"disabled"),
                ("cannot find function `disabled_nested` in this scope", 24, b"disabled_nested"),
                ("cannot find module or crate `disabled_nested` in this scope", 25, b"disabled_nested"),
                ("module `private` is private", 27, b"private"),
            },
        )
        run_case(
            work / "service-gates", work / "target", "renamed_facade", "service-gates.rs",
            errors={
                ("cannot find function `disabled` in this scope", 21, b"disabled"),
                ("cannot find module or crate `disabled` in this scope", 22, b"disabled"),
                ("cannot find function `disabled_nested` in this scope", 24, b"disabled_nested"),
                ("cannot find module or crate `disabled_nested` in this scope", 25, b"disabled_nested"),
            },
        )
        run_case(
            work / "command-options", work / "target", "renamed_facade", "command-options.rs",
            errors={
                ("unknown command option; use name, aliases, or machine", 4, b'rename = "custom"'),
                ("use bare #[args] for an explicit argument group", 9, b"#[args(prefix)]"),
            },
        )
        run_case(
            work / "invalid-activation", work / "target", "renamed_facade", "invalid-activation.rs",
            errors={
                ("duplicate #[command] activation; keep only one command attribute", 5, b"#[command]"),
                ("duplicate #[command] activation; keep only one command attribute", 10, b"#[renamed_facade::command]"),
                ('malformed command options; use name = "...", aliases = [...], or machine = false', 14, b'"build"'),
                ("malformed flag options; use #[flag(short = 'x')]", 19, b"'j'"),
                ("use only one input marker per Args field", 25, b"#[flag]"),
            },
        )
        run_case(work / "positionals", work / "target", "renamed_facade", "positionals.rs")
        run_case(
            work / "positional-conflicts", work / "target", "renamed_facade",
            "positional-conflicts.rs",
            errors={
                ("use only one input marker per command parameter", 7, b"#[flag]"),
                ("duplicate positional argument name", 14, b"r#value"),
                ("only 'help' is supported on #[arg]", 18, b'default'),
            },
        )
        run_case(work / "flags", work / "target", "renamed_facade", "flags.rs")
        run_case(work / "help-text", work / "target", "renamed_facade", "help-text.rs")
        run_case(
            work / "invalid-help", work / "target", "renamed_facade", "invalid-help.rs",
            errors={
                ("help text must be a string literal", 4, b"42"),
                ("only 'help' is supported on #[arg]", 7, b"short"),
                ("help option declared more than once", 10, b"help"),
                ("help text must be a string literal", 13, b"42"),
            },
        )
        run_case(
            work / "flag-conflicts", work / "target", "renamed_facade", "flag-conflicts.rs",
            errors={
                ("duplicate short option '-j'", 5, b"'j'"),
                ("duplicate effective option name", 9, b"r#jobs"),
                ("short option must be one ASCII letter or digit in single quotes", 13, b'"jj"'),
                ("short option must be one ASCII letter or digit", 17, b"'-'"),
                ("use an explicit short option: short = 'x'", 21, b"short"),
            },
        )
        run_case(work / "groups", work / "target", "renamed_facade", "groups.rs")
        run_case(
            work / "group-conflicts", work / "target", "renamed_facade", "group-conflicts.rs",
            errors={
                ("evaluation panicked: input declaration 'jobs' conflicts with an earlier CLI name or short option", 12, b"jobs"),
                ("evaluation panicked: input declaration 'options' conflicts with an earlier CLI name or short option", 16, b"options"),
                ("Args requires a struct with named fields", 20, b"Tuple"),
                ("Args fields require #[arg] or #[flag]", 25, b"value"),
                ("nested Args groups are not supported; use #[arg] or #[flag] on a leaf field", 31, b"#[args]"),
            },
        )
        run_case(
            work / "handwritten-group", work / "target", "renamed_facade", "handwritten-group.rs",
            errors=[("mismatched types", 12, b"Handwritten")] * 2,
        )
        run_case(
            work / "legacy-group-trait", work / "target", "renamed_facade", "legacy-group-trait.rs",
            errors={("unresolved import `renamed_facade::__internal::DerivedArgs`", 1, b"DerivedArgs")},
        )
        # #308: symmetric composed tokio_multithread setters — immutable
        # bindings cannot call them (E0596), and without the feature the
        # methods do not exist on either composed type (E0599).
        run_case(
            work / "tokio-multithread-setter", work / "target", "renamed_facade",
            "tokio-multithread-setter.rs", features=["tokio-multithread"],
            errors={
                ("cannot borrow `root` as mutable, as it is not declared as mutable", 10, b"root"),
                ("cannot borrow `app` as mutable, as it is not declared as mutable", 16, b"app"),
            },
        )
        run_case(
            work / "tokio-setter-absent", work / "target", "renamed_facade",
            "tokio-setter-absent.rs",
            errors={
                ("no method named `tokio_multithread` found for struct `RootApplication<D>` in the current scope", 10, b"tokio_multithread"),
                ("no method named `tokio_multithread` found for struct `CommandApplication` in the current scope", 16, b"tokio_multithread"),
            },
        )
        # 06.08/#17: native returns compile-check against the internal
        # NativeReturn seam; unsupported shapes and overlapping impls fail.
        run_case(work / "native-returns", work / "target", "renamed_facade", "native-returns.rs")
        run_case(
            work / "invalid-returns", work / "target", "renamed_facade",
            "invalid-returns.rs",
            # The async unsupported shape is covered by the pass-case
            # async handler and command_output. Since #20 the adapter
            # guard also bounds MachineCapable, so shapes failing both
            # bounds report each bound once at the same span.
            errors={
                ("the trait bound `u32: coconsole::__internal::NativeReturn` is not satisfied", 4, b"#[command]"),
                ("the trait bound `u32: coconsole::__internal::MachineCapable` is not satisfied", 4, b"#[command]"),
                ("the trait bound `Result<String, String>: coconsole::__internal::NativeReturn` is not satisfied", 9, b"#[command]"),
                ("the trait bound `Result<String, String>: coconsole::__internal::MachineCapable` is not satisfied", 9, b"#[command]"),
                ("the trait bound `Result<Result<String, CommandError>, CommandError>: coconsole::__internal::NativeReturn` is not satisfied", 14, b"#[command]"),
            },
        )
        run_case(
            work / "overlapping-return", work / "target", "renamed_facade",
            "overlapping-return.rs",
            errors={
                ("only traits defined in the current crate can be implemented for types defined outside of the crate", 3, b"impl NativeReturn for String"),
            },
        )
        # #18: facade CommandOutput trait — text-only and JSON-capable
        # implementations compile with and without the `json` feature;
        # an implementation without text rendering fails to compile.
        run_case(work / "command-output", work / "target", "renamed_facade", "command-output.rs")
        run_case(
            work / "command-output-json", work / "target", "renamed_facade",
            "command-output.rs", features=["json"],
        )
        run_case(
            work / "invalid-command-output", work / "target", "renamed_facade",
            "invalid-command-output.rs",
            errors={("not all trait items implemented, missing: `render_text`", 5, b"impl CommandOutput for Count")},
        )
        run_case(
            work / "removed-command-result", work / "target", "renamed_facade",
            "removed-command-result.rs",
            errors={("unresolved import `renamed_facade::__internal::CommandResult`", 1, b"::renamed_facade::__internal::CommandResult")},
        )
        # #20: machine = false on handlers and reuse registrations,
        # in both feature configurations; only the literal false is
        # accepted, so force-enable, non-boolean, and duplicate forms
        # are compile errors.
        run_case(work / "machine-mode", work / "target", "renamed_facade", "machine-mode.rs")
        run_case(
            work / "machine-mode-json", work / "target", "renamed_facade",
            "machine-mode.rs", features=["json"],
        )
        run_case(
            work / "invalid-machine-mode", work / "target", "renamed_facade",
            "invalid-machine-mode.rs",
            errors={
                ("command machine option only accepts false; a command can disable machine mode but cannot force-enable it", 5, b"true"),
                ("command machine option must be the boolean literal false", 9, b"1"),
                ("duplicate command machine option", 13, b"machine"),
                ("command machine option only accepts false; a command can disable machine mode but cannot force-enable it", 20, b"true"),
            },
        )
        # #19: unconditional CommandOutput derive. The text-only fixture
        # compiles in both feature combinations (same expansion, no
        # serde); the JSON fixture needs the facade `json` serializer
        # plus the user's own `Serialize` impl, written against the
        # already-locked `serde_core` so offline resolution works.
        serde_dep = 'serde_core = "1"\n'
        run_case(work / "output-derive", work / "target", "renamed_facade", "output-derive.rs")
        run_case(
            work / "output-derive-json-feature", work / "target", "renamed_facade",
            "output-derive.rs", features=["json"],
        )
        run_case(
            work / "output-derive-json", work / "target", "renamed_facade",
            "output-derive-json.rs", features=["json"], extra_deps=serde_dep,
        )
        # #19 loud failure: a JSON-opted type without the facade `json`
        # feature fails to compile instead of degrading to text.
        run_case(
            work / "output-derive-json-off", work / "target", "renamed_facade",
            "output-derive-json.rs", extra_deps=serde_dep,
            errors={
                ("cannot find function `serialize_json` in module `::renamed_facade::__internal`", 5, b"Status"),
            },
        )
        run_case(
            work / "invalid-output-derive", work / "target", "renamed_facade",
            "invalid-output-derive.rs", features=["json"], extra_deps=serde_dep,
            errors={
                ("unknown coconsole option; use `json`", 4, b"bogus"),
                ("duplicate coconsole option `json`", 14, b"json"),
                ("coconsole option `json` needs a boolean value; use bare `json` or `json = true`", 24, b'"yes"'),
                ("coconsole attribute needs an option; use #[coconsole(json)]", 34, b"coconsole()"),
                ("duplicate #[coconsole] attribute; keep only one", 45, b"coconsole(json)"),
                ("`NoDisplay` doesn't implement `std::fmt::Display`", 55, b"NoDisplay"),
                ("the trait bound `JsonWithoutSerialize: serde::Serialize` is not satisfied", 59, b"JsonWithoutSerialize"),
            },
        )
        # Container attributes and composition macros: register_all
        # generation plus compose_services!/compose_hooks!.
        run_case(work / "container", work / "target", "renamed_facade", "container.rs")
        # app! generates build/build_sync/run entry points; the
        # multithread flavor needs the facade tokio features.
        run_case(
            work / "app", work / "target", "renamed_facade", "app.rs",
            features=["tokio-multithread"],
        )
    print("PASS: facade, signatures, descriptors, public command attribute, and diagnostics.")


if __name__ == "__main__":
    main()
