#!/usr/bin/env python3
"""Matched release and incremental builds of the declarative facade (Linux)."""

import argparse
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
SCALES = (1, 100, 500)
MODES = ("manual", "attribute")


def command(args, cwd, env=None):
    completed = subprocess.run(
        args, cwd=cwd, env=env, check=False, capture_output=True, text=True,
    )
    if completed.returncode:
        raise RuntimeError(f"{args} ({completed.returncode})\n{completed.stderr}")
    return completed.stdout.strip()


def elapsed(args, cwd, env=None):
    start = time.perf_counter()
    value = command(args, cwd, env)
    return 1000 * (time.perf_counter() - start), value


def source(mode, scale, change="original"):
    text = ["use coconsole::{Application, Commands};"]
    if mode == "attribute":
        text.append("use coconsole::command;")
    for i in range(scale):
        rust_name = f"command_{i:03}"
        cli_name = f"command-{i:03}"
        last = i == scale - 1
        short = "x" if last and change == "metadata" else "v"
        tweak = 1 if last and change == "body" else 0
        if mode == "attribute":
            text += [
                "#[command]",
                f"fn {rust_name}(#[arg] value: u64, #[flag(short = '{short}')] verbose: bool) -> String {{",
            ]
        else:
            text.append(f"fn {rust_name}(value: u64, verbose: bool) -> String {{")
        text += [f"    (value * {i + 1} + u64::from(verbose) * 7 + {tweak}).to_string()", "}"]
        if mode == "manual":
            # Technical control only: use the same hidden ABI as generated code.
            # Do not expose or document this as a supported registration path.
            text += [
                f"mod {rust_name} {{",
                " use coconsole::__internal::*;",
                " pub const COMMAND: CommandDescriptor<()> = generated_command((), |_| metadata(), Some(bind));",
                " fn metadata() -> CommandMetadata<'static> {",
                "    const INPUTS: &[PublicInput<'static>] = &[",
                '      PublicInput::new(CommandName::new("value"), InputKind::Positional, Validation::None),',
                '      PublicInput::new(CommandName::new("verbose"), InputKind::Flag {',
                f"          mode: FlagMode::Switch, aliases: &[], short: ShortFlag::new('{short}')",
                "      }, Validation::None),",
                "    ];",
                f'    CommandMetadata::new(CommandIdentity::new(CommandName::new("{rust_name}"),',
                f'      CommandName::new("{cli_name}"), &[]), SchemaVersion::new(1), INPUTS)',
                " }",
                " fn bind(input: &Invocation) -> Result<Box<dyn std::any::Any>, CommandError> {",
                "    let mut tokens = input.positionals();",
                '    let value = required_positional::<u64>("value", tokens.next())?;',
                '    if tokens.next().is_some() { return Err(CommandError::invalid_usage("too many positional arguments")); }',
                '    let verbose = flag_switch("verbose", input.option("verbose"))?;',
                f"    Ok(Box::new(super::{rust_name}(value, verbose)))",
                " }",
                "}",
            ]
    text += [
        "fn main() -> std::process::ExitCode {",
        " let commands = Commands::compose(|commands| {",
        *(f"   commands.register(command_{i:03}::COMMAND);" for i in range(scale)),
        " }).expect(\"valid command registry\");",
        ' Application::new("macro-cost").commands(commands).expect("valid composition").run()',
        "}",
    ]
    return "\n".join(text) + "\n"


def program_args(binary, scale, change="original"):
    return [str(binary), f"command-{scale - 1:03}", "12", "-x" if change == "metadata" else "-v"]


def check_run(binary, scale, cwd, change="original"):
    duration, output = elapsed(program_args(binary, scale, change), cwd)
    expected = str(12 * scale + 7 + (change == "body"))
    if output != expected:
        raise RuntimeError(f"{change}: expected {expected}, received {output}")
    return duration


def environment(target, jobs, *, incremental=False):
    env = os.environ.copy()
    env.update(CARGO_TARGET_DIR=str(target), CARGO_BUILD_JOBS=str(jobs),
               CARGO_INCREMENTAL="1" if incremental else "0")
    # Overrides that could invalidate the matched profiles are removed.
    for key in tuple(env):
        if key.startswith("CARGO_PROFILE_"):
            del env[key]
    for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"):
        env.pop(key, None)
    return env


def make_fixture(path, repo):
    (path / "src").mkdir(parents=True)
    (path / "Cargo.toml").write_text(
        '[package]\nname = "macro-cost"\nversion = "0.0.0"\nedition = "2024"\n'
        '[workspace]\n[dependencies]\n'
        f'coconsole = {{ path = {json.dumps(str(repo / "crates/coconsole"))}, default-features = false }}\n',
        encoding="utf-8",
    )
    shutil.copyfile(repo / "Cargo.lock", path / "Cargo.lock")


def set_source(path, text):
    # Filesystem mtime must advance relative to the prior Cargo invocation.
    (path / "src/main.rs").write_text(text, encoding="utf-8")


def measure_fixture(root, mode, scale, sample, runtime_samples, jobs):
    fixture = root / "fixture"
    set_source(fixture, source(mode, scale))
    with tempfile.TemporaryDirectory(prefix="clean-", dir=root) as clean:
        release = Path(clean) / "release/macro-cost"
        build = ["cargo", "build", "--offline", "--locked"]
        clean_ms, _ = elapsed([*build, "--release"], fixture, environment(clean, jobs))
        stripped = Path(clean) / "stripped"
        command(["strip", "-o", str(stripped), str(release)], fixture)
        size = stripped.stat().st_size
        runtime = [check_run(stripped, scale, fixture) for _ in range(runtime_samples)]

    warm = root / "warm"
    warm_env = environment(warm, jobs, incremental=True)
    command(build, fixture, warm_env)
    set_source(fixture, source(mode, scale, "body"))
    body_ms, _ = elapsed(build, fixture, warm_env)
    check_run(warm / "debug/macro-cost", scale, fixture, "body")
    set_source(fixture, source(mode, scale))
    command(build, fixture, warm_env)
    set_source(fixture, source(mode, scale, "metadata"))
    metadata_ms, _ = elapsed(build, fixture, warm_env)
    check_run(warm / "debug/macro-cost", scale, fixture, "metadata")
    return dict(sample=sample, commands=scale, mode=mode, clean_ms=clean_ms,
                warm_body_ms=body_ms, warm_metadata_ms=metadata_ms,
                stripped_bytes=size, runtime_ms=runtime)


def stat(values):
    return dict(median=round(statistics.median(values), 3),
                min=round(min(values), 3), max=round(max(values), 3))


def cpu_name():
    return next((line.split(":", 1)[1].strip()
                 for line in Path("/proc/cpuinfo").read_text().splitlines()
                 if line.startswith("model name")), "not reported")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=ROOT)
    parser.add_argument("--samples", type=int, default=3)
    parser.add_argument("--runtime-samples", type=int, default=7)
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--candidate", type=Path,
                        help="paired alternative checkout, tested at 500 commands")
    parser.add_argument("--only-host", action="store_true")
    parser.add_argument("--only-scale", type=int, choices=SCALES)
    parser.add_argument("--only-attribute", action="store_true")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if min(args.samples, args.runtime_samples, args.jobs) < 1:
        parser.error("sample, runtime and job counts must be positive")
    repo = args.repo.resolve()
    candidate = args.candidate.resolve() if args.candidate else None
    result = {
        "revision": command(["git", "rev-parse", "HEAD"], repo),
        "dirty": bool(command(["git", "status", "--porcelain"], repo)),
        "rustc": command(["rustc", "-Vv"], repo), "cargo": command(["cargo", "-V"], repo),
        "os": platform.platform(), "cpu": cpu_name(), "available_cpus": len(os.sched_getaffinity(0)),
        "cargo_jobs": args.jobs, "planned_samples": args.samples,
        "runtime_samples_per_binary": args.runtime_samples,
        "profiles": {"clean": "release, no incremental, warmed download cache, fresh target",
                     "warm": "dev, incremental, build after one source edit",
                     "host": "release, no incremental, warmed download cache, fresh macro-only target"},
        "host_graph": command(["cargo", "tree", "--locked", "--offline", "-p", "coconsole-macros",
                               "-e", "normal,build,features"], repo).replace(str(repo), "<checkout>").splitlines(),
        "host_clean_ms": [], "candidate_host_clean_ms": [], "samples": [],
        "candidate_revision": command(["git", "rev-parse", "HEAD"], candidate) if candidate else None,
        "candidate_dirty": bool(command(["git", "status", "--porcelain"], candidate))
        if candidate else None,
    }
    with tempfile.TemporaryDirectory(prefix="coconsole-compile-") as folder:
        root = Path(folder)
        fixture = root / "fixture"
        make_fixture(fixture, repo)
        set_source(fixture, source("attribute", 1))
        command(["cargo", "update", "--offline", "--workspace"], fixture)
        if candidate:
            candidate_root = root / "candidate"
            candidate_fixture = candidate_root / "fixture"
            make_fixture(candidate_fixture, candidate)
            set_source(candidate_fixture, source("attribute", 1))
            command(["cargo", "update", "--offline", "--workspace"], candidate_fixture)
        for n in range(args.samples):
            hosts = [(repo, "host_clean_ms")]
            if candidate:
                hosts.append((candidate, "candidate_host_clean_ms"))
            for host_repo, key in hosts[::(-1 if n % 2 else 1)]:
                with tempfile.TemporaryDirectory(prefix="host-", dir=root) as target:
                    duration, _ = elapsed(
                        ["cargo", "build", "--release", "--offline", "--locked",
                         "-p", "coconsole-macros"],
                        host_repo, environment(target, args.jobs),
                    )
                    result[key].append(duration)
            if args.only_host:
                continue
            for scale in ((args.only_scale,) if args.only_scale else SCALES):
                modes = ("attribute",) if args.only_attribute else MODES
                variants = [(root, mode, mode) for mode in modes]
                if candidate and scale == 500:
                    variants.append((candidate_root, "attribute", "candidate"))
                for fixture_root, source_mode, mode in variants[::(-1 if n % 2 else 1)]:
                    row = measure_fixture(fixture_root, source_mode, scale, n + 1,
                                          args.runtime_samples, args.jobs)
                    row["mode"] = mode
                    result["samples"].append(row)
                    print(f"{mode} {scale} sample {n+1}: {row['clean_ms']:.1f} ms clean",
                          flush=True)
    result["host_summary"] = stat(result["host_clean_ms"])
    if result["candidate_host_clean_ms"]:
        result["candidate_host_summary"] = stat(result["candidate_host_clean_ms"])
    result["summary"] = []
    for scale in SCALES:
        for mode in (*MODES, "candidate"):
            rows = [r for r in result["samples"] if (r["commands"], r["mode"]) == (scale, mode)]
            if not rows:
                continue
            summary = dict(commands=scale, mode=mode)
            for key in ("clean_ms", "warm_body_ms", "warm_metadata_ms", "stripped_bytes"):
                summary[key] = stat([r[key] for r in rows])
            summary["runtime_ms"] = stat([v for r in rows for v in r["runtime_ms"]])
            result["summary"].append(summary)
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
