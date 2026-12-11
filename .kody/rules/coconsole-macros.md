---
title: "Macros and generated adapters"
scope: "file"
path: ["crates/coconsole-macros/**"]
severity_min: "low"
---

## Instructions

Procedural macros and generated descriptor/invocation adapters. Generated
code reaches the facade only through the hidden generated-code ABI;
that creates no Cargo edge from this crate back to the facade, and no
handwritten component adapters or manual factories may appear here or in
consumers. End-to-end macro coverage lives in downstream fixtures
(`crates/coconsole-macros/tests/run-fixtures.py`), not in a reverse
dev edge to `coconsole-testing`.
