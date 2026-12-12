# Coconsole design references

Status: design reference index. This directory preserves the design discussions, not evidence of implemented functionality.

- [Vision and scope](vision.md)
- [Approved architecture decisions and superseded alternatives](decisions.md)
- [Architecture and declarative API](architecture.md)
- [Illustrative API examples](api-examples.md)
- [Implementation research notes](implementation-notes.md)
- [Human and agent experience](agent-experience.md)
- [Research and alternatives](research.md)
- [Prior art, frameworks and forum references](prior-art.md)
- [QA toolchain](qa-toolchain.md) — implemented QA tiers, fitness functions, and deferred-tool blockers
- [Coding standard](coding-standard.md) — canonical idiomatic Rust patterns, error policy, and enforcement classification

Approved behavioral contracts take precedence over illustrative syntax. Latest decisions supersede earlier proposals. Do not introduce a parallel manual API, a TUI framework, or mandatory async runtime. Do not treat candidate dependencies or uncompiled examples as established APIs. Resolve open implementation questions through focused prototypes and document results before changing approved contracts.

The agreed license is MIT OR Apache-2.0.
