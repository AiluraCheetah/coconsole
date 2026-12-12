"""Synthetic-tree tests for scripts/check_test_organization.py."""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

import check_test_organization as guard


def write(root: Path, rel: str, text: str) -> Path:
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    return path


def run_check(root: Path, substage="00.08", allowlist_text=""):
    allowlist = root / "allowlist.txt"
    allowlist.write_text(allowlist_text)
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = guard.check(root, substage, allowlist)
    return code, out.getvalue()


class OrganizationTests(unittest.TestCase):
    def test_counter_outside_support_home_flagged_function_local_allowed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write(root, "crates/coconsole/tests/x.rs",
                  "static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());\n"
                  "#[test] fn t() { static LOCAL: AtomicUsize = AtomicUsize::new(0); }\n")
            write(root, "crates/coconsole/tests/common/mod.rs",
                  "pub static SHARED: Mutex<Vec<String>> = Mutex::new(Vec::new());\n")
            code, out = run_check(root)
            self.assertEqual(1, code)
            self.assertIn("TO-CNT-01 crates/coconsole/tests/x.rs:1:", out)
            # The same-line function-local static on line 2 is allowed.
            self.assertNotIn("x.rs:2:", out)
            self.assertNotIn("common/mod.rs", out)

    def test_src_scan_starts_at_cfg_test(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write(root, "crates/coconsole-core/src/lib.rs",
                  "static GLOBAL: Mutex<Vec<String>> = Mutex::new(Vec::new());\n"
                  "#[cfg(test)]\nmod tests { static INNER: Mutex<Vec<String>> = Mutex::new(Vec::new()); }\n")
            code, out = run_check(root)
            self.assertEqual(1, code)
            self.assertIn("TO-CNT-01 crates/coconsole-core/src/lib.rs:3:", out)
            self.assertNotIn("lib.rs:1:", out)

    def test_helper_and_internal_rules(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write(root, "crates/coconsole/tests/x.rs",
                  "struct Gate { open: bool }\n"
                  "use coconsole::__internal::execute_root;\n")
            code, out = run_check(root)
            self.assertEqual(1, code)
            self.assertIn("TO-HLP-01 crates/coconsole/tests/x.rs:1:", out)
            self.assertIn("TO-INT-01 crates/coconsole/tests/x.rs:2:", out)

    def test_one_lock_per_crate_even_in_support(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write(root, "crates/coconsole/tests/common/mod.rs",
                  "pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());\n")
            write(root, "crates/coconsole/src/test_support.rs",
                  "pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());\n")
            code, out = run_check(root)
            self.assertEqual(1, code)
            self.assertIn("2 TEST_LOCK declarations", out)

    def test_dup_helper_across_homes(self):
        body = "pub fn helper() -> u32 {\n    42\n}\n"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write(root, "crates/coconsole/tests/common/mod.rs", body)
            write(root, "crates/coconsole/src/test_support.rs", body)
            code, out = run_check(root)
            self.assertEqual(1, code)
            self.assertIn("TO-DUP-01", out)
            write(root, "crates/coconsole/src/test_support.rs",
                  "pub fn helper() -> u32 {\n    7\n}\n")
            code, out = run_check(root)
            self.assertEqual(0, code)

    def test_allowlist_and_expiry(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write(root, "crates/coconsole/tests/x.rs",
                  "use coconsole::__internal::execute_root;\n")
            allow = "TO-INT-01 crates/coconsole/tests/x.rs 00.08 seeded for test\n"
            code, out = run_check(root, allowlist_text=allow)
            self.assertEqual(0, code)
            self.assertIn("allowlisted=1", out)
            code, out = run_check(root, substage="00.09", allowlist_text=allow)
            self.assertEqual(1, code)
            self.assertIn("TO-EXP-01", out)
            bad = "TO-INT-01 crates/coconsole/tests/x.rs soon seeded\n"
            code, out = run_check(root, allowlist_text=bad)
            self.assertEqual(1, code)
            self.assertIn("MALFORMED", out)


if __name__ == "__main__":
    unittest.main()
