"""Test-organization compliance check (Layer A standard).

Implements the rules in docs/designs/standardizing-tests-and-stage-08-
testing-tools.md (Technical Plan, compliance check) reconciled with
ADR-22's amendment (the coconsole-test-support leaf is a sanctioned
support home for cross-crate bounded-wait/gate/recorder helpers):

- TO-LCK-01: at most one TEST_LOCK declaration per crate, only in a
  support home.
- TO-CNT-01: no module-level static counters/locks outside support
  homes; function-local per-test statics are allowed.
- TO-HLP-01: no Gate/run_bounded/reset helper definitions outside
  support homes.
- TO-INT-01: no coconsole::__internal import in facade tests outside
  the facade support homes.
- TO-DUP-01: the same helper defined in both support homes of one
  crate with an identical whitespace-normalized body.

Allowlist entries match by (rule, path): a seeded exception
suppresses later violations of the same rule in that file until it
expires. That is the design's format; the expiry is the bound on
the risk, and Layer A completion requires an empty allowlist.

Scanned universe: crates/*/tests/**/*.rs (excluding fixtures/**) and
#[cfg(test)] regions of crates/*/src/**/*.rs. Scanning is stdlib-only
line/brace analysis, not a Rust AST: string/comment contents can in
principle fool it, production heads are read up to the first
#[cfg(test)] boundary for the unwrap-style rules, and support-home
classification is by path. That is the documented limitation of this
checker (see references/qa-toolchain.md / docs/testing/README.md).

Usage: python scripts/check_test_organization.py --current-substage XX.YY
Exit 0 only with zero unallowlisted violations and zero expired
allowlist entries. Raw per-rule counts are always printed.
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ALLOWLIST = Path(__file__).with_name("test_organization_allowlist.txt")

TEST_LOCK_RE = re.compile(r"\bstatic\s+TEST_LOCK\b")
COUNTER_RE = re.compile(
    r"\bstatic\s+[A-Za-z_][A-Za-z0-9_]*\s*:\s*(Atomic|Mutex|OnceLock)\b"
)
HELPER_RE = re.compile(
    r"^\s*(pub\s+)?(struct\s+Gate\b|fn\s+run_bounded\b|fn\s+reset(_[a-z_]+)?\s*\()"
)
INTERNAL_RE = re.compile(r"coconsole::__internal|__internal::")
FN_RE = re.compile(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(")


def is_support_home(rel: Path) -> bool:
    # rel is root-relative: crates/<crate>/...
    parts = rel.parts
    if len(parts) >= 4 and parts[2] == "tests" and parts[3] == "common":
        return True
    if len(parts) >= 4 and parts[2] == "src" and parts[3] == "test_support.rs":
        return True
    if "tests" in parts and parts[-1] == "test_support.rs":
        return True
    # ADR-22 leaf: sanctioned home for cross-crate test helpers.
    if len(parts) >= 3 and parts[1] == "coconsole-test-support" and parts[2] == "src":
        return True
    return False


def strip_strings_and_comments(lines):
    out = []
    for line in lines:
        stripped = re.sub(r'"(?:\\.|[^"\\])*"', '""', line)
        stripped = re.sub(r"//.*$", "", stripped)
        out.append(stripped)
    return out


def scan_file(path: Path, rel: Path):
    """Yield (rule, rel, lineno, message) violations for one file."""
    text = path.read_text()
    lines = text.splitlines()
    violations = []
    support = is_support_home(rel)
    # For src files only the #[cfg(test)] region is test code.
    start = 0
    if len(rel.parts) > 2 and rel.parts[2] == "src":
        start = next(
            (i for i, line in enumerate(lines) if line.lstrip().startswith("#[cfg(test)]")),
            len(lines),
        )
    cleaned = strip_strings_and_comments(lines)
    depth = 0
    fn_depths = []  # depths at which a fn body brace opened
    pending_fn = False
    for index in range(start, len(lines)):
        raw = lines[index]
        line = cleaned[index].strip()
        lineno = index + 1
        if re.search(r"\bfn\b", line):
            pending_fn = True
        for char in line:
            if char == "{":
                depth += 1
                if pending_fn:
                    fn_depths.append(depth)
                    pending_fn = False
            elif char == "}":
                if fn_depths and depth == fn_depths[-1]:
                    fn_depths.pop()
                depth -= 1
        if TEST_LOCK_RE.search(line) and not support:
            violations.append(
                ("TO-LCK-01", rel, lineno, "TEST_LOCK declared outside a support home")
            )
        if COUNTER_RE.search(line) and not support and not fn_depths:
            violations.append(
                ("TO-CNT-01", rel, lineno, "module-level static counter/lock outside support homes; "
                 "classify per-test (function-local) vs per-binary (support module)")
            )
        if HELPER_RE.search(line) and not support:
            violations.append(
                ("TO-HLP-01", rel, lineno, "Gate/run_bounded/reset helper defined outside support homes")
            )
        if (
            parts_is_test_target(rel)
            and rel.parts[1] == "coconsole"
            and INTERNAL_RE.search(line)
            and not support
        ):
            violations.append(
                ("TO-INT-01", rel, lineno, "direct coconsole::__internal use outside facade support homes")
            )
    return violations


def parts_is_test_target(rel: Path) -> bool:
    return len(rel.parts) > 2 and rel.parts[2] == "tests"


def scan_dup_helpers(root: Path):
    """TO-DUP-01: identical normalized fn bodies in both homes of a crate."""
    violations = []
    for crate_dir in sorted((root / "crates").iterdir()):
        if not crate_dir.is_dir():
            continue
        homes = {
            "integration": crate_dir / "tests" / "common",
            "inline": crate_dir / "src" / "test_support.rs",
        }
        bodies = {}
        for home_name, home in homes.items():
            files = sorted(home.rglob("*.rs")) if home.is_dir() else (
                [home] if home.is_file() else []
            )
            for path in files:
                rel = path.relative_to(root)
                text = path.read_text()
                for match in FN_RE.finditer(text):
                    name = match.group(1)
                    brace = text.find("{", match.end())
                    if brace < 0:
                        continue
                    depth = 0
                    end = brace
                    for position in range(brace, len(text)):
                        if text[position] == "{":
                            depth += 1
                        elif text[position] == "}":
                            depth -= 1
                            if depth == 0:
                                end = position
                                break
                    normalized = " ".join(text[brace : end + 1].split())
                    bodies.setdefault(name, {})[home_name] = (rel, normalized)
        for name, by_home in bodies.items():
            if set(by_home) == {"integration", "inline"}:
                if by_home["integration"][1] == by_home["inline"][1]:
                    rel = by_home["inline"][0]
                    violations.append(
                        ("TO-DUP-01", rel, 1, f"helper `{name}` duplicated identically in both support homes")
                    )
    return violations


def parse_allowlist(path: Path):
    entries = []
    if not path.exists():
        return entries
    for raw in path.read_text().splitlines():
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        fields = line.split(" ")
        if len(fields) < 4:
            entries.append(("MALFORMED", path.name, 0, f"allowlist entry needs RULE path expires reason: {raw!r}"))
            continue
        rule, rel, expires = fields[0], fields[1], fields[2]
        if not re.fullmatch(r"\d+\.\d+", expires):
            entries.append(("MALFORMED", path.name, 0, f"allowlist expiry must be XX.YY substage: {raw!r}"))
            continue
        entries.append((rule, rel, expires, " ".join(fields[3:])))
    return entries


def substage_key(text: str):
    major, minor = text.split(".", 1)
    return int(major) * 1000 + int(minor)


def check(root: Path, current_substage: str, allowlist_path: Path = ALLOWLIST):
    crates = root / "crates"
    violations = []
    for path in sorted(crates.glob("*/tests/**/*.rs")):
        rel = path.relative_to(root)
        if "fixtures" in rel.parts:
            continue
        violations.extend(scan_file(path, rel))
    for path in sorted(crates.glob("*/src/**/*.rs")):
        rel = path.relative_to(root)
        if "tests" in rel.parts:
            continue
        violations.extend(scan_file(path, rel))
    # One TEST_LOCK per crate even inside a support home (TO-LCK-01):
    # count declarations across the crate's scanned files.
    per_crate_locks = {}
    for path in sorted(crates.glob("*/src/**/*.rs")) + sorted(crates.glob("*/tests/**/*.rs")):
        rel = path.relative_to(root)
        if "fixtures" in rel.parts:
            continue
        for match in TEST_LOCK_RE.finditer(path.read_text()):
            per_crate_locks.setdefault(rel.parts[1], []).append(rel)
    for crate, rels in sorted(per_crate_locks.items()):
        if len(rels) > 1:
            violations.append(
                ("TO-LCK-01", rels[0], 1, f"{len(rels)} TEST_LOCK declarations in crate {crate} (at most one, in a support home)")
            )
    violations.extend(scan_dup_helpers(root))
    violations.sort(key=lambda v: (str(v[1]), v[2], v[0]))

    entries = parse_allowlist(allowlist_path)
    current = substage_key(current_substage)
    expired = []
    allowlisted_keys = set()
    for entry in entries:
        if entry[0] == "MALFORMED":
            expired.append(entry)
            continue
        rule, rel, expires, _reason = entry
        if current > substage_key(expires):
            expired.append(
                ("TO-EXP-01", Path(rel), 1, f"allowlist entry expired at substage {expires} (current {current_substage})")
            )
        else:
            allowlisted_keys.add((rule, rel))
    unallowlisted = [v for v in violations if (v[0], str(v[1])) not in allowlisted_keys]
    for rule, rel, lineno, message in violations:
        marker = "allowlisted" if (rule, str(rel)) in allowlisted_keys and (rule, rel, lineno, message) not in expired else ""
        print(f"{rule} {rel}:{lineno}: {message}" + (f" [{marker}]" if marker else ""))
    for rule, rel, lineno, message in expired:
        print(f"{rule} {rel}:{lineno}: {message}")
    rules = sorted({v[0] for v in violations} | {e[0] for e in entries if e[0] != "MALFORMED"})
    for rule in rules:
        raw = sum(1 for v in violations if v[0] == rule)
        allowed = sum(1 for v in violations if v[0] == rule and (rule, str(v[1])) in allowlisted_keys
                      and (rule, v[1], v[2], v[3]) not in expired)
        print(f"{rule}: raw={raw} allowlisted={allowed}")
    if expired:
        print(f"TO-EXP-01: raw={len(expired)} allowlisted=0")
    return 1 if (unallowlisted or expired) else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--current-substage", required=True, help="e.g. 00.08 (CI passes explicitly)")
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--allowlist", default=str(ALLOWLIST))
    args = parser.parse_args()
    return check(Path(args.root), args.current_substage, Path(args.allowlist))


if __name__ == "__main__":
    sys.exit(main())
