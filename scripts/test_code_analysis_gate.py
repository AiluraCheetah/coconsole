"""Regression guard for the calibrated Rust code analysis gate."""

import pathlib
import tomllib
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github" / "workflows" / "rust-code-analysis.yml"
QUALITY_DOC = ROOT / "docs" / "quality.md"
CONFIG = ROOT / "rust-code-analysis.toml"


class CodeAnalysisGateTests(unittest.TestCase):
    def setUp(self):
        self.workflow = WORKFLOW.read_text(encoding="utf-8")

    def test_thresholds_are_the_calibrated_values(self):
        for line in (
            'cognitive-threshold: "140"',
            'cyclomatic-threshold: "180"',
            'sloc-threshold: "850"',
            'maintainability-threshold: "-35"',
        ):
            self.assertIn(line, self.workflow)

    def test_excludes_cover_targets_tests_and_fixtures(self):
        line = next(
            entry
            for entry in self.workflow.splitlines()
            if entry.strip().startswith("excludes:")
        )
        for pattern in (
            "**/target/**",
            "**/tests/**",
            "**/tests.rs",
            "**/tests/fixtures/**",
        ):
            self.assertIn(pattern, line)

    def test_workflow_change_triggers_its_own_analysis(self):
        self.assertEqual(
            2,
            self.workflow.count('- ".github/workflows/rust-code-analysis.yml"'),
        )

    def test_config_file_matches_workflow(self):
        # The local config deliberately duplicates the workflow inputs;
        # this guard keeps the two from drifting apart.
        config = tomllib.loads(CONFIG.read_text(encoding="utf-8"))
        analysis = config["analysis"]
        thresholds = config["thresholds"]
        for line in (
            f'cognitive-threshold: "{thresholds["cognitive"]}"',
            f'cyclomatic-threshold: "{thresholds["cyclomatic"]}"',
            f'sloc-threshold: "{thresholds["sloc"]}"',
            f'maintainability-threshold: "{thresholds["maintainability"]}"',
            f'output-dir: {analysis["output-dir"]}',
        ):
            self.assertIn(line, self.workflow)
        for path in analysis["paths"]:
            self.assertIn(f"paths: {path}", self.workflow)
        excludes_line = next(
            entry
            for entry in self.workflow.splitlines()
            if entry.strip().startswith("excludes:")
        )
        for pattern in analysis["excludes"]:
            self.assertIn(pattern, excludes_line)

    def test_documented_command_matches_workflow_excludes(self):
        doc = QUALITY_DOC.read_text(encoding="utf-8")
        for pattern in (
            "-X '**/target/**'",
            "-X '**/tests/**'",
            "-X '**/tests.rs'",
            "-X '**/tests/fixtures/**'",
        ):
            self.assertIn(pattern, doc)
        self.assertNotIn(
            "No such threshold or mandatory tool is selected", doc
        )


if __name__ == "__main__":
    unittest.main()
