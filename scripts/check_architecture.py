"""Verify Coconsole's declared crate boundaries and resolved feature paths."""
import json
from pathlib import Path
import re
import subprocess
import sys

# Consumer -> (normal, dev). Keep synchronized with docs/architecture/crate-boundaries.md.
CORE = "coconsole-core"
FACADE = "coconsole"
CONTAINER = "coconsole-container"
CONFIG = "coconsole-config"
MACROS = "coconsole-macros"
TESTING = "coconsole-testing"
TEST_SUPPORT = "coconsole-test-support"
CLI = "coconsole-cli"
ALLOWED = {
    CORE: (set(), set()),
    CONTAINER: ({CORE}, {CORE, TEST_SUPPORT}),
    CONFIG: ({CORE}, {CORE}),
    # Dev-only facade edge for the trybuild UI tests (tests/ui.rs);
    # normal macros -> facade stays forbidden.
    MACROS: (set(), {FACADE}),
    FACADE: ({CORE, CONTAINER, CONFIG, MACROS}, {CORE, CONTAINER, CONFIG, MACROS, TEST_SUPPORT}),
    TESTING: ({FACADE, CORE}, {FACADE, CORE}),
    TEST_SUPPORT: (set(), set()),
    CLI: ({FACADE}, {FACADE, TESTING}),
}
CLAP = {"clap", "clap_builder", "clap_derive"}
TOKIO = {"tokio", "tokio-macros"}
SIGNALS = {"ctrlc"}
JSON_SERDE = {"serde", "serde_core", "serde_json", "itoa", "ryu", "memchr"}
CORE_FORBIDDEN = CLAP | TOKIO | SIGNALS | JSON_SERDE
CONSUMER_FORBIDDEN = {TESTING, CLI, "ratatui"}


def declarations(packages):
    errors = []
    names = {p["name"] for p in packages}
    if names != ALLOWED.keys():
        errors.append(f"Workspace package mismatch: {sorted(names ^ ALLOWED.keys())}")
    for package in packages:
        name = package["name"]
        if name not in ALLOWED:
            continue
        normal, dev = ALLOWED[name]
        for dep in package["dependencies"]:
            target = dep["name"]  # Underlying package, even if renamed.
            kind = dep["kind"] or "normal"
            allowed = {"normal": normal, "dev": dev}.get(kind, set())
            if target in ALLOWED and target not in allowed:
                errors.append(f"Forbidden {kind} edge: {name} -> {target}")
            if name == CORE and target in CORE_FORBIDDEN:
                errors.append(f"Forbidden core dependency: {target}")
            if name == FACADE and target == CONFIG and kind == "normal" and not dep["optional"]:
                errors.append("Facade configuration dependency must be optional")
        if name == FACADE:
            macros = [
                dep for dep in package["dependencies"]
                if dep["name"] == MACROS and dep["kind"] is None and not dep["optional"]
                and dep["target"] is None
            ]
            if not macros:
                errors.append("Facade needs a non-optional, untargeted proc-macro dependency")
            features = package["features"]
            if "json" not in features or "json" in features.get("default", []):
                errors.append("JSON must be opt-in: a facade feature absent from the default set")
            if features.get("json") != ["dep:serde_core", "dep:serde_json"]:
                errors.append("Facade JSON serializer must be gated behind the optional dep:serde_core and dep:serde_json features")
            if features.get("tokio") != ["dep:tokio"]:
                errors.append("Facade Tokio integration must be gated behind the optional dep:tokio feature")
            if features.get("tokio-multithread") != ["tokio", "tokio/rt-multi-thread"]:
                errors.append("Facade Tokio multithread opt-in must imply the tokio feature and enable tokio/rt-multi-thread")
            if features.get("signals") != ["dep:ctrlc"]:
                errors.append("Facade signal bridge must be gated behind the optional dep:ctrlc feature")
        if name == MACROS and not any("proc-macro" in t["kind"] for t in package["targets"]):
            errors.append("Macro target must be a host proc macro")
    return errors


CORE_CONTRACT_IMPORT = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?use\s+coconsole_core::", re.MULTILINE
)
CORE_CONTRACT_ALLOWED = {"lib.rs", "core_contracts.rs"}


def core_contract_import_errors(src_root):
    """Facade internals reach core contracts only through core_contracts.

    `lib.rs` keeps the public re-exports and the hidden generated-code ABI;
    every other facade module must import via `crate::core_contracts`.
    """
    errors = []
    for path in sorted(src_root.rglob("*.rs")):
        rel = path.relative_to(src_root)
        if rel.name in CORE_CONTRACT_ALLOWED and len(rel.parts) == 1:
            continue
        if CORE_CONTRACT_IMPORT.search(path.read_text()):
            errors.append(
                f"Facade module {rel} imports coconsole_core directly; "
                "use crate::core_contracts instead"
            )
    return errors


QA_ONLY_DEPENDENCIES = {"petgraph", "tokio-util", "loom", "proptest", "trybuild"}


def fitness_errors(root, packages):
    """Architecture fitness functions (see references/qa-toolchain.md).

    Path-scoped structural scans complementing the dependency-graph
    checks: they pin module-direction invariants that full tests would
    only catch indirectly. The Box::leak scan reads production code
    before the first #[cfg(test)] module in each file (the convention
    in this workspace); comments are stripped for the graph check.
    """
    errors = []
    for package in packages:
        for dep in package["dependencies"]:
            if (dep["kind"] or "normal") in ("normal", "build") and dep["name"] in QA_ONLY_DEPENDENCIES:
                errors.append(
                    f"QA-only crate {dep['name']} must not be a normal/build "
                    f"dependency of {package['name']} (dev-dependencies only)"
                )
    crates = root / "crates"
    for path in sorted(crates.glob("*/src/**/*.rs")):
        head = path.read_text().split("#[cfg(test)]", 1)[0]
        if "Box::leak" in head:
            errors.append(f"Production source {path.relative_to(root)} uses Box::leak; own the storage instead")
    execution = crates / FACADE / "src" / "execution"
    for path in sorted(execution.rglob("*.rs")):
        if re.search(r"\b(RootApplication|CommandApplication)\b", path.read_text()):
            errors.append(
                f"Execution module {path.relative_to(root)} references application types; "
                "execution must not depend on the application model"
            )
    graph = crates / CONTAINER / "src" / "registry" / "graph"
    for path in sorted(graph.rglob("*.rs")):
        for line in path.read_text().splitlines():
            if line.lstrip().startswith("//"):
                continue
            if re.search(r"\bFrozenServices\b", line):
                errors.append(
                    f"Graph module {path.relative_to(root)} references FrozenServices; "
                    "validation entry points live with the registry"
                )
                break
    macros_src = crates / MACROS / "src"
    for path in sorted(macros_src.rglob("*.rs")):
        if ".sync_only()" in path.read_text():
            errors.append(
                f"Macro generation {path.relative_to(root)} calls sync_only(); "
                "the generated sync builder must not silently drop async hooks"
            )
    return errors


def cargo(*args):
    return subprocess.check_output(
        ["cargo", *args], cwd=Path(__file__).resolve().parents[1], text=True
    )


def tree(package, flags):
    lines = cargo("tree", "--locked", "-p", package, "-e", "normal,build",
                  "--prefix", "none", "--format", "{p}", *flags).splitlines()
    return {line.split()[0] for line in lines if line.strip()}


def resolved(core, minimal, default, tokio, multithread, signals, json):
    errors = []
    for mode, found, forbidden in [
        ("core", core, CORE_FORBIDDEN | {FACADE}),
        ("minimal facade", minimal, TOKIO | SIGNALS | JSON_SERDE | CONSUMER_FORBIDDEN),
        ("default facade", default, TOKIO | SIGNALS | CONSUMER_FORBIDDEN),
        ("tokio facade", tokio, CONSUMER_FORBIDDEN),
        ("tokio-multithread facade", multithread, CONSUMER_FORBIDDEN),
        ("signals facade", signals, CONSUMER_FORBIDDEN),
        ("json facade", json, CONSUMER_FORBIDDEN),
    ]:
        if matched := found & forbidden:
            errors.append(f"Forbidden {mode} dependencies: {', '.join(sorted(matched))}")
    for mode, found in [("minimal", minimal), ("default", default), ("tokio", tokio), ("tokio-multithread", multithread), ("signals", signals), ("json", json)]:
        if MACROS not in found:
            errors.append(f"Facade is missing its proc-macro dependency in {mode} build")
    if not (tokio & TOKIO):
        errors.append("Facade tokio feature resolved no Tokio dependency")
    if not (multithread & TOKIO):
        errors.append("Facade tokio-multithread feature resolved no Tokio dependency")
    if not (signals & SIGNALS):
        errors.append("Facade signals feature resolved no ctrlc dependency")
    if not (json & JSON_SERDE):
        errors.append("Facade json feature resolved no serde_json dependency")
    return errors


def main():
    packages = json.loads(cargo("metadata", "--locked", "--no-deps", "--format-version", "1"))["packages"]
    errors = declarations(packages)
    root = Path(__file__).resolve().parents[1]
    errors.extend(core_contract_import_errors(root / "crates" / FACADE / "src"))
    errors.extend(fitness_errors(root, packages))
    if not errors:
        errors.extend(resolved(
            tree(CORE, ["--all-features"]),
            tree(FACADE, ["--no-default-features"]),
            tree(FACADE, []),
            tree(FACADE, ["--no-default-features", "--features", "tokio"]),
            tree(FACADE, ["--no-default-features", "--features", "tokio-multithread"]),
            tree(FACADE, ["--no-default-features", "--features", "signals"]),
            tree(FACADE, ["--no-default-features", "--features", "json"]),
        ))
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print("Declared crate boundaries, facade core-contract imports, core/minimal/default/tokio/tokio-multithread/signals/json dependency paths, and architecture fitness functions passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
