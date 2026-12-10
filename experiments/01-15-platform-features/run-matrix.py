"""Execute and record Coconsole's isolated platform/feature probe on the current host."""

import argparse
import json
from pathlib import Path
import platform
import re
import subprocess

HERE = Path(__file__).resolve().parent
OPTIONAL = {"serde_json", "tokio", "toml", "ctrlc", "fs2"}
MATRIX = {
    "minimal-sync-json-off": (["--no-default-features"], set(), False),
    "default-json": ([], {"serde_json"}, False),
    "json-opt-in": (["--no-default-features", "--features", "json"], {"serde_json"}, False),
    "async-current-thread": (["--no-default-features", "--features", "async"], {"tokio"}, False),
    "async-multithread-opt-in": (["--no-default-features", "--features", "multithread"], {"tokio"}, True),
    "config-only": (["--no-default-features", "--features", "config"], {"toml"}, False),
    "signals-locks": (["--no-default-features", "--features", "signals,locks"], {"ctrlc", "fs2"}, False),
    "all": (["--all-features"], OPTIONAL, True),
}


def run(*args):
    print("+", " ".join(args), flush=True)
    result = subprocess.run(args, cwd=HERE, check=False, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=180)
    if result.returncode:
        raise RuntimeError(f"exit {result.returncode}\n{result.stdout}\n{result.stderr}")
    return result.stdout.strip()


def evidence_lines(tree):
    return tree.replace(str(HERE), "<experiment>").replace(HERE.as_posix(), "<experiment>").splitlines()


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--output", type=Path, help="write JSON evidence to this path")
    args = cli.parse_args()
    info = {
        "os": platform.system(),
        "release": platform.release(),
        "architecture": platform.machine(),
        "rustc": run("rustc", "--version", "--verbose"),
        "cargo": run("cargo", "--version"),
        "variants": {},
    }
    try:
        for variation, (flags, expected, multithread) in MATRIX.items():
            tree = run("cargo", "tree", "--locked", "-e", "normal,build", "--prefix", "none", *flags)
            packages = {line.split()[0] for line in tree.splitlines() if line.strip()}
            if packages & OPTIONAL != expected:
                raise AssertionError(f"{variation}: expected {expected}, resolved {packages & OPTIONAL}")
            tokio_features = ""
            if "tokio" in expected:
                tokio_features = run("cargo", "tree", "--locked", "-e", "features", "--prefix", "none", "-i", "tokio", *flags)
                observed = bool(re.search(r'tokio feature "rt-multi-thread"', tokio_features))
                if observed != multithread:
                    raise AssertionError(f"{variation}: unexpected Tokio multithread selection\n{tokio_features}")
            tests = run("cargo", "test", "--locked", *flags)
            ran = re.findall(r"^test (.+) \.\.\. ok$", tests, re.MULTILINE)
            if len(ran) < 4:
                raise AssertionError(f"{variation}: platform probes did not execute\n{tests}")
            coverage = sorted(expected)
            print(f"{variation}: {len(ran)} passing tests; observed optional deps {coverage}", flush=True)
            info["variants"][variation] = {
                "flags": flags,
                "expected_and_observed_optional_dependencies": coverage,
                "tokio_multithread": multithread,
                "normal_build_tree": evidence_lines(tree),
                "tokio_feature_tree": evidence_lines(tokio_features),
                "passing_tests": sorted(ran),
            }
    except Exception as error:
        info["error"] = f"{type(error).__name__}: {error}"
        raise
    finally:
        if args.output:
            args.output.write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
