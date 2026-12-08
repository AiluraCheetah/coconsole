"""Run the rust-code-analysis gate locally from rust-code-analysis.toml.

The CLI itself only accepts flags and knows no thresholds; this runner
translates the config into those flags, then enforces the per-file
thresholds exactly like the workflow's composite action does.
Requires Python 3.11+ (tomllib) and `rust-code-analysis-cli` on PATH.
"""

import json
import pathlib
import shutil
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]
CONFIG = ROOT / "rust-code-analysis.toml"

EXIT_OK = 0
EXIT_VIOLATIONS = 1
EXIT_ERROR = 2


def load_config():
    return tomllib.loads(CONFIG.read_text(encoding="utf-8"))


def metric(data, *keys):
    value = data
    for key in keys:
        if not isinstance(value, dict):
            return 0
        value = value.get(key, 0)
    return value or 0


def violations_for(path, data, thresholds):
    checks = [
        ("cognitive", metric(data, "metrics", "cognitive", "sum"),
         lambda v: v > thresholds["cognitive"], thresholds["cognitive"]),
        ("cyclomatic", metric(data, "metrics", "cyclomatic", "sum"),
         lambda v: v > thresholds["cyclomatic"], thresholds["cyclomatic"]),
        ("sloc", metric(data, "metrics", "loc", "sloc"),
         lambda v: v > thresholds["sloc"], thresholds["sloc"]),
        ("maintainability", metric(data, "metrics", "mi", "mi_original"),
         lambda v: v < thresholds["maintainability"],
         thresholds["maintainability"]),
    ]
    failed = [
        f"{name}={value}>{limit}" if name != "maintainability"
        else f"{name}={value}<{limit}"
        for name, value, breaches, limit in checks
        if breaches(value)
    ]
    return f"{path}: {' '.join(failed)}" if failed else None


def main():
    binary = shutil.which("rust-code-analysis-cli")
    if binary is None:
        print(
            "rust-code-analysis-cli is not on PATH. Install the version "
            "pinned by crates/coconsole-internal-tools with: "
            "cargo install --locked rust-code-analysis-cli "
            "--version <pinned version>",
            file=sys.stderr,
        )
        return EXIT_ERROR

    config = load_config()
    analysis = config["analysis"]
    thresholds = config["thresholds"]
    output_dir = ROOT / analysis["output-dir"]

    if output_dir.exists():
        shutil.rmtree(output_dir)
    output_dir.mkdir(parents=True)

    args = [binary, "-m", "-O", analysis["format"]]
    if analysis.get("pretty"):
        args.append("--pr")
    for path in analysis["paths"]:
        args += ["-p", path]
    for pattern in analysis["excludes"]:
        args += ["-X", pattern]
    args += ["-o", str(output_dir)]

    result = subprocess.run(args, cwd=ROOT, capture_output=True, text=True)
    if result.returncode != 0:
        print("rust-code-analysis-cli failed:", file=sys.stderr)
        print(result.stderr or result.stdout, file=sys.stderr)
        return EXIT_ERROR

    json_files = sorted(output_dir.rglob("*.json"))
    if not json_files:
        print(
            "rust-code-analysis-cli produced no metrics; refusing to "
            "pass an empty analysis.",
            file=sys.stderr,
        )
        return EXIT_ERROR

    violations = []
    for json_path in json_files:
        data = json.loads(json_path.read_text(encoding="utf-8"))
        violation = violations_for(json_path, data, thresholds)
        if violation:
            violations.append(violation)

    if violations:
        print("Threshold violations:")
        for violation in violations:
            print(f"  {violation}")
        return EXIT_VIOLATIONS
    print("All configured thresholds passed.")
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main())
