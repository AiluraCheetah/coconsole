"""Regression guard for the calibrated Rust code analysis gate."""

import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github" / "workflows" / "rust-code-analysis.yml"
QUALITY_DOC = ROOT / "docs" / "quality.md"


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
