"""Linux synthetic CLI benchmark. Uses only the Python standard library."""
import argparse
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent
TIERS = {"std": [], "clap": ["cli"], "clap-di": ["di"], "clap-di-toml": ["config"], "clap-di-toml-tokio": ["async"]}
SCALES = (1, 10, 100, 500)
SAMPLE_FIELDS = (
    "checksum", "handler_ns", "threads", "peak_rss_kib_at_measurement",
    "alloc_calls", "realloc_calls", "requested_bytes", "process_ns",
    "launcher_ru_maxrss_kib",
)


def cargo(*args, env=None):
    return subprocess.check_output(["cargo", *args], cwd=HERE, env=env, text=True)


def once(binary, scale, repetitions):
    env = {**os.environ, "SPIKE_COMMANDS": str(scale)}
    with tempfile.TemporaryFile() as output:
        start = time.perf_counter_ns()
        child = subprocess.Popen(
            [binary, f"command-{scale - 1}", "17", str(repetitions)], env=env, stdout=output,
        )
        _, status, usage = os.wait4(child.pid, 0)
        elapsed = time.perf_counter_ns() - start
        child.returncode = os.waitstatus_to_exitcode(status)
        if child.returncode != 0:
            raise RuntimeError(f"child failed: {child.returncode}")
        output.seek(0)
        result = json.load(output)
    expected = (3 * (17 * repetitions + repetitions * (repetitions - 1) // 2)) % 2**64
    if result["checksum"] != expected:
        raise RuntimeError(f"non-equivalent workload: expected {expected}, got {result}")
    return {**result, "process_ns": elapsed, "launcher_ru_maxrss_kib": usage.ru_maxrss}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--samples", type=int, default=5)
    p.add_argument("--repeat", type=int, default=100000)
    p.add_argument("--output", type=Path, required=True)
    options = p.parse_args()
    if platform.system() != "Linux" or options.samples < 3 or options.repeat < 1:
        p.error("requires Linux, at least 3 samples, and positive repeat")
    cpu_info = Path("/proc/cpuinfo").read_text()
    result = {
        "compiler": subprocess.check_output(["rustc", "-vV"], cwd=HERE, text=True).strip(),
        "cargo": cargo("--version").strip(),
        "kernel_and_arch": platform.uname()._asdict() | {"node": "redacted"},
        "cpu_model": next((line.split(":", 1)[1].strip() for line in cpu_info.splitlines() if line.startswith("model name")), "unknown"),
        "logical_cpus": os.cpu_count(),
        "profile": "release; symbols stripped; separate clean Cargo target per tier",
        "sample_fields": SAMPLE_FIELDS,
        "samples_per_scale": options.samples,
        "handler_repetitions": [1, options.repeat],
        "tiers": {},
    }
    with tempfile.TemporaryDirectory(prefix="coconsole-performance-") as temporary:
        # Build all variants first so cold build workload cannot contaminate timing of runtime cases.
        binaries = {}
        for tier, features in TIERS.items():
            target = Path(temporary) / tier
            env = {**os.environ, "CARGO_TARGET_DIR": str(target), "CARGO_INCREMENTAL": "0"}
            flags = ["--no-default-features"] + (["--features", features[0]] if features else [])
            start = time.perf_counter_ns()
            cargo("build", "--release", "--locked", "--offline", *flags, env=env)
            build_ns = time.perf_counter_ns() - start
            binary = target / "release" / "poc-01-14-performance-baselines"
            dep_lines = cargo("tree", "--locked", "--offline", "-e", "normal,build", "--prefix", "none", *flags, env=env).splitlines()
            dependencies = sorted({line.removesuffix(" (*)") for line in dep_lines if not line.startswith("poc-")})
            result["tiers"][tier] = {
                "features": features,
                "binary_bytes": binary.stat().st_size,
                "cold_build_ns": build_ns,
                "target_regular_file_bytes": sum(p.stat().st_size for p in target.rglob("*") if p.is_file() and not p.is_symlink()),
                "unique_resolved_dependency_entries": len(dependencies),
                "dependency_entries": dependencies,
                "runs": {},
            }
            binaries[tier] = binary
        for scale in SCALES:
            for repeat in (1, options.repeat):
                runs = {tier: [] for tier in TIERS}
                for sample in range(options.samples):
                    # Rotate order across samples; avoid one tier always having first-run bias.
                    keys = list(TIERS)
                    for tier in keys[sample % len(keys):] + keys[:sample % len(keys)]:
                        runs[tier].append(once(binaries[tier], scale, repeat))
                for tier, samples in runs.items():
                    result["tiers"][tier]["runs"][f"{scale}/{repeat}"] = {
                        "samples": [[r[key] for key in SAMPLE_FIELDS] for r in samples],
                        "median_process_ns": statistics.median(r["process_ns"] for r in samples),
                        "median_handler_ns": statistics.median(r["handler_ns"] for r in samples),
                    }
    options.output.write_text(json.dumps(result, separators=(",", ":")) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
