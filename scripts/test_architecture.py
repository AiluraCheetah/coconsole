"""Positive and negative contract fixtures for the workspace checker."""
import unittest

import check_architecture as guard


def dependency(name, kind=None, *, optional=False):
    return {"name": name, "kind": kind, "optional": optional, "target": None}


def workspace():
    packages = {
        name: {"name": name, "features": {}, "dependencies": [], "targets": []}
        for name in guard.ALLOWED
    }
    packages[guard.FACADE]["dependencies"] = [dependency(guard.MACROS)]
    packages[guard.FACADE]["features"] = {"default": [], "json": ["dep:serde_core", "dep:serde_json"], "tokio": ["dep:tokio"], "tokio-multithread": ["tokio", "tokio/rt-multi-thread"], "signals": ["dep:ctrlc"]}
    packages[guard.MACROS]["targets"] = [{"kind": ["proc-macro"]}]
    return packages


class ArchitectureTests(unittest.TestCase):
    def test_valid_graph_and_permitted_dev_edge(self):
        # The CLI can use testing as a dev dependency without exposing it to consumers.
        packages = workspace()
        packages[guard.CLI]["dependencies"] = [dependency(guard.TESTING, "dev")]
        self.assertEqual([], guard.declarations(packages.values()))

    def test_test_support_is_dev_only_leaf(self):
        # (#307) Facade/container tests may dev-use the leaf; normal or leaf-outgoing edges are forbidden.
        packages = workspace()
        packages[guard.FACADE]["dependencies"].append(dependency(guard.TEST_SUPPORT, "dev"))
        packages[guard.CONTAINER]["dependencies"].append(dependency(guard.TEST_SUPPORT, "dev"))
        self.assertEqual([], guard.declarations(packages.values()))
        for owner, target, kind in [
            (guard.FACADE, guard.TEST_SUPPORT, None),
            (guard.CONTAINER, guard.TEST_SUPPORT, None),
            (guard.TEST_SUPPORT, guard.CORE, "dev"),
        ]:
            with self.subTest(owner=owner, target=target, kind=kind):
                packages = workspace()
                packages[owner]["dependencies"].append(dependency(target, kind))
                self.assertIn(f"Forbidden {kind or 'normal'} edge: {owner} -> {target}",
                              guard.declarations(packages.values()))

    def test_forbidden_edges_including_optional_build_and_dev(self):
        # Optional, build and dev edges must not evade the crate dependency allowlist.
        for owner, target, kind in [
            (guard.CORE, guard.FACADE, None),
            (guard.FACADE, guard.TESTING, None),
            (guard.MACROS, guard.CORE, "build"),
            (guard.CONFIG, guard.MACROS, "dev"),
        ]:
            with self.subTest(owner=owner, target=target, kind=kind):
                packages = workspace()
                packages[owner]["dependencies"].append(dependency(target, kind, optional=True))
                self.assertIn(f"Forbidden {kind or 'normal'} edge: {owner} -> {target}",
                              guard.declarations(packages.values()))

    def test_json_feature_must_be_opt_in(self):
        # (#20, P8/D18) JSON exists as a feature but never in the default set.
        packages = workspace()
        packages[guard.FACADE]["features"]["default"] = ["json"]
        self.assertIn("JSON must be opt-in: a facade feature absent from the default set",
                      guard.declarations(packages.values()))
        packages = workspace()
        del packages[guard.FACADE]["features"]["json"]
        self.assertIn("JSON must be opt-in: a facade feature absent from the default set",
                      guard.declarations(packages.values()))

    def test_configuration_cannot_be_mandatory(self):
        # A required config dependency would defeat the facade's minimal feature set.
        packages = workspace()
        packages[guard.FACADE]["dependencies"].append(dependency(guard.CONFIG))
        self.assertIn("Facade configuration dependency must be optional",
                      guard.declarations(packages.values()))

    def test_resolved_paths(self):
        # Clap belongs in the facade, not in core; Tokio must stay out of the minimal facade.
        minimal = {guard.FACADE, guard.MACROS, "clap"}
        tokio = minimal | {"tokio"}
        signals = minimal | {"ctrlc"}
        json_set = minimal | {"serde_json", "serde_core"}
        self.assertEqual([], guard.resolved({guard.CORE}, minimal, minimal, tokio, tokio, signals, json_set))
        self.assertIn("Forbidden minimal facade dependencies: tokio",
                      guard.resolved({guard.CORE}, tokio, minimal, tokio, tokio, signals, json_set))
        self.assertIn("Forbidden default facade dependencies: tokio",
                      guard.resolved({guard.CORE}, minimal, tokio, tokio, tokio, signals, json_set))
        self.assertIn("Facade tokio feature resolved no Tokio dependency",
                      guard.resolved({guard.CORE}, minimal, minimal, minimal, tokio, signals, json_set))
        self.assertIn("Facade tokio-multithread feature resolved no Tokio dependency",
                      guard.resolved({guard.CORE}, minimal, minimal, tokio, minimal, signals, json_set))
        self.assertIn("Forbidden core dependencies: clap",
                      guard.resolved({guard.CORE, "clap"}, minimal, minimal, tokio, tokio, signals, json_set))
        # The signal bridge must stay out of the minimal/default facade and core.
        self.assertIn("Forbidden minimal facade dependencies: ctrlc",
                      guard.resolved({guard.CORE}, signals, minimal, tokio, tokio, signals, json_set))
        self.assertIn("Forbidden default facade dependencies: ctrlc",
                      guard.resolved({guard.CORE}, minimal, signals, tokio, tokio, signals, json_set))
        self.assertIn("Facade signals feature resolved no ctrlc dependency",
                      guard.resolved({guard.CORE}, minimal, minimal, tokio, tokio, minimal, json_set))
        # The JSON serializer (#19) must stay out of the minimal facade and core.
        self.assertIn("Forbidden minimal facade dependencies: serde_core, serde_json",
                      guard.resolved({guard.CORE}, json_set, minimal, tokio, tokio, signals, json_set))
        self.assertIn("Facade json feature resolved no serde_json dependency",
                      guard.resolved({guard.CORE}, minimal, minimal, tokio, tokio, signals, minimal))
        self.assertIn("Forbidden core dependencies: serde_core",
                      guard.resolved({guard.CORE, "serde_core"}, minimal, minimal, tokio, tokio, signals, json_set))

    def test_facade_deep_core_imports_route_through_core_contracts(self):
        # Only lib.rs (public surface/ABI) and core_contracts.rs may name coconsole_core.
        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "lib.rs").write_text("pub use coconsole_core::error::CommandError;\n")
            (root / "core_contracts.rs").write_text("pub(crate) use coconsole_core::capability;\n")
            (root / "parser.rs").write_text("use crate::core_contracts::error::CommandError;\n")
            self.assertEqual([], guard.core_contract_import_errors(root))

            (root / "parser.rs").write_text("use coconsole_core::error::CommandError;\n")
            nested = root / "dispatch"
            nested.mkdir()
            (nested / "tests.rs").write_text("pub use coconsole_core::metadata::CommandName;\n")
            errors = guard.core_contract_import_errors(root)
            self.assertEqual(2, len(errors))
            self.assertTrue(all("imports coconsole_core directly" in e for e in errors))

    def test_fitness_functions(self):
        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            execution = root / "crates" / "coconsole" / "src" / "execution"
            graph = root / "crates" / "coconsole-container" / "src" / "registry" / "graph"
            macros = root / "crates" / "coconsole-macros" / "src"
            facade_src = root / "crates" / "coconsole" / "src"
            for directory in (execution, graph, macros):
                directory.mkdir(parents=True)
            (execution / "x.rs").write_text("pub fn f() {}\n")
            (graph / "x.rs").write_text("// FrozenServices mentioned in a comment.\npub fn f() {}\n")
            (macros / "x.rs").write_text("pub fn f() {}\n")
            (facade_src / "leak.rs").write_text(
                "pub fn f() {}\n#[cfg(test)]\nmod tests { fn t() { let _ = Box::leak(Box::new(1)); } }\n"
            )
            self.assertEqual([], guard.fitness_errors(root, workspace().values()))

            (execution / "x.rs").write_text("fn f(app: &RootApplication<()>) {}\n")
            errors = guard.fitness_errors(root, workspace().values())
            self.assertTrue(any("execution must not depend" in e for e in errors))
            (execution / "x.rs").write_text("pub fn f() {}\n")

            (graph / "x.rs").write_text("fn f(s: &FrozenServices) {}\n")
            errors = guard.fitness_errors(root, workspace().values())
            self.assertTrue(any("validation entry points live with the registry" in e for e in errors))
            (graph / "x.rs").write_text("pub fn f() {}\n")

            (facade_src / "leak.rs").write_text("pub fn f() { let _ = Box::leak(Box::new(1)); }\n")
            errors = guard.fitness_errors(root, workspace().values())
            self.assertTrue(any("uses Box::leak" in e for e in errors))
            (facade_src / "leak.rs").write_text("pub fn f() {}\n")

            (macros / "x.rs").write_text("fn f() { let _ = hooks.sync_only(); }\n")
            errors = guard.fitness_errors(root, workspace().values())
            self.assertTrue(any("silently drop async hooks" in e for e in errors))
            (macros / "x.rs").write_text("pub fn f() {}\n")

            packages = workspace()
            packages[guard.CONTAINER]["dependencies"].append(dependency("petgraph"))
            errors = guard.fitness_errors(root, packages.values())
            self.assertTrue(any("QA-only crate petgraph" in e for e in errors))
            packages = workspace()
            packages[guard.CONTAINER]["dependencies"].append(dependency("proptest", "dev"))
            self.assertEqual([], guard.fitness_errors(root, packages.values()))

    def test_core_rejects_facade_and_tokio(self):
        # Resolved dependency auditing rejects forbidden transitive core edges.
        minimal = {guard.FACADE, guard.MACROS}
        tokio = minimal | {"tokio"}
        signals = minimal | {"ctrlc"}
        json_set = minimal | {"serde_json", "serde_core"}
        self.assertIn("Forbidden core dependencies: coconsole",
                      guard.resolved({guard.CORE, guard.FACADE}, minimal, minimal, tokio, tokio, signals, json_set))
        self.assertIn("Forbidden core dependencies: tokio",
                      guard.resolved({guard.CORE, "tokio"}, minimal, minimal, tokio, tokio, signals, json_set))
        self.assertIn("Forbidden core dependencies: ctrlc",
                      guard.resolved({guard.CORE, "ctrlc"}, minimal, minimal, tokio, tokio, signals, json_set))


if __name__ == "__main__":
    unittest.main()
