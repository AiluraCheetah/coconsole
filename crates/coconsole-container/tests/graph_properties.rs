//! Property-based determinism and cycle contracts for declared-graph
//! validation. Generators build registries through the public API with
//! all-sync transient `u32` services, so whole-graph validation can
//! only fail on cycles (missing/type/ownership are satisfied by
//! construction), isolating the cycle and determinism properties.

use std::any::TypeId;

use coconsole_container::{
    ConstructorMode, DependencyGraphError, DependencyOwnership, DependencyRequest, FrozenServices,
    ServiceDescriptor, ServiceIdentity, ServiceIdentityRef, ServiceLifetime, Services,
};
use proptest::prelude::*;

const NAMES: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];

fn build_one() -> u32 {
    1
}

fn registry(node_count: usize, edges: &[(usize, usize)]) -> FrozenServices {
    let mut services = Services::new();
    for (index, name) in NAMES.iter().take(node_count).enumerate() {
        let deps: Vec<DependencyRequest> = edges
            .iter()
            .filter(|(from, _)| *from == index)
            .map(|(_, to)| {
                DependencyRequest::required_typed(
                    ServiceIdentityRef::new(NAMES[*to]),
                    TypeId::of::<u32>(),
                    DependencyOwnership::Owned,
                )
            })
            .collect();
        // Test-only leak: descriptors require a 'static dependency slice.
        let deps: &'static [DependencyRequest] = Box::leak(deps.into_boxed_slice());
        services
            .register(ServiceDescriptor::generated(
                ServiceIdentity::<u32>::new(name),
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                deps,
                build_one as fn() -> u32,
            ))
            .unwrap();
    }
    services.freeze()
}

fn prune(node_count: usize, edges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let mut kept: Vec<(usize, usize)> = edges
        .into_iter()
        .filter(|(from, to)| *from < node_count && *to < node_count)
        .collect();
    kept.sort_unstable();
    kept.dedup();
    kept
}

fn raw_graph() -> impl Strategy<Value = (usize, Vec<(usize, usize)>)> {
    (
        1usize..=8,
        prop::collection::vec((0usize..8, 0usize..8), 0..14),
    )
        .prop_map(|(node_count, edges)| (node_count, prune(node_count, edges)))
}

#[test]
fn graph_properties() {
    proptest!(|((node_count, edges) in raw_graph())| {
        // Determinism on arbitrary declared graphs: repeated whole-graph
        // and sync-handler validation of one frozen registry agree.
        let arbitrary = registry(node_count, &edges);
        prop_assert_eq!(arbitrary.validate(), arbitrary.validate());
        let roots: Vec<&'static str> = NAMES.iter().take(node_count).copied().collect();
        prop_assert_eq!(
            arbitrary.validate_sync_handler("handler", &roots),
            arbitrary.validate_sync_handler("handler", &roots),
        );

        // Acyclic by construction (dependencies only on lower indices):
        // validation must succeed outright.
        let acyclic: Vec<(usize, usize)> = edges.iter().copied().filter(|(from, to)| to < from).collect();
        let dag = registry(node_count, &acyclic);
        prop_assert_eq!(dag.validate(), Ok(()));

        // A dependency chain from the last node down to the first, plus
        // a back edge making the first depend on the last, closes a
        // cycle through every node whenever at least two nodes exist.
        prop_assume!(node_count >= 2);
        let mut cyclic: Vec<(usize, usize)> = (1..node_count).map(|i| (i, i - 1)).collect();
        cyclic.push((0, node_count - 1));
        let cyclic_registry = registry(node_count, &cyclic);
        match cyclic_registry.validate() {
            Err(DependencyGraphError::Cycle { path }) => {
                prop_assert!(path.len() >= 2);
                prop_assert_eq!(path.first(), path.last());
            }
            other => prop_assert!(false, "expected Cycle, got {other:?}"),
        }
    });
}
