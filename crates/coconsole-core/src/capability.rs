//! Optional capability boundaries.
//!
//! These contracts describe which optional capabilities are available without
//! pulling parser, runtime, or serialization implementations into core. A
//! reserved capability is not proof of availability.

/// Optional capability classes.
///
/// This list is intentionally non-exhaustive.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum Capability {
    /// Asynchronous execution support.
    Async,
    /// JSON output support.
    Json,
    /// Full JSON Schema export support.
    JsonSchema,
    /// Configuration loading support.
    Configuration,
}

/// Availability of an optional capability at the contract boundary.
///
/// A reserved capability is not proof of availability and does not count as
/// enabled.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Availability {
    /// The capability is available.
    Available,
    /// The capability is not available.
    Unavailable,
    /// The capability is declared or reserved, but no supporting implementation
    /// is available. This is not proof of availability.
    Reserved,
}

/// The availability boundary for one optional capability.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct CapabilityBoundary {
    /// The capability this boundary describes.
    capability: Capability,
    /// The availability granted by this boundary.
    availability: Availability,
}

impl CapabilityBoundary {
    /// Creates a capability boundary.
    pub const fn new(capability: Capability, availability: Availability) -> Self {
        Self {
            capability,
            availability,
        }
    }

    /// The capability described by this boundary.
    pub const fn capability(&self) -> Capability {
        self.capability
    }

    /// The declared availability.
    pub const fn availability(&self) -> Availability {
        self.availability
    }
}

#[cfg(test)]
mod tests {
    use super::{Availability, Capability, CapabilityBoundary};

    #[test]
    fn reserved_scaffold_feature_is_not_proof_of_availability() {
        let reserved_json = CapabilityBoundary::new(Capability::Json, Availability::Reserved);

        assert_eq!(reserved_json.capability(), Capability::Json);
        assert_eq!(reserved_json.availability(), Availability::Reserved);
    }

    #[test]
    fn represents_unavailable_capability_without_enabling_it() {
        let async_runtime = CapabilityBoundary::new(Capability::Async, Availability::Unavailable);

        assert_eq!(async_runtime.capability(), Capability::Async);
        assert_eq!(async_runtime.availability(), Availability::Unavailable);
    }

    #[test]
    fn represents_available_capability_explicitly() {
        let json = CapabilityBoundary::new(Capability::Json, Availability::Available);

        assert_eq!(json.availability(), Availability::Available);
    }
}
