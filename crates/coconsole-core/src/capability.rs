//! Optional capability boundaries.
//!
//! These contracts describe which approved capabilities are available without
//! pulling parser, runtime, or serialization implementations into core. A
//! reserved scaffold feature is not proof of availability.

/// Approved optional capability classes.
///
/// This list is intentionally non-exhaustive: the production capability catalog
/// is not finalized.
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
/// A reserved scaffold feature is not proof of availability and must not be
/// treated as enabled.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Availability {
    /// The capability is available.
    Available,
    /// The capability is not available.
    Unavailable,
    /// The capability is declared or reserved by a scaffold/feature slot, but no
    /// supporting implementation is available. This is not proof of availability.
    Reserved,
}

/// The availability boundary for one optional capability.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct CapabilityBoundary {
    capability: Capability,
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

    /// Returns `true` only when the capability is actually available.
    ///
    /// Reserved scaffold features return `false`.
    pub const fn is_available(&self) -> bool {
        matches!(self.availability, Availability::Available)
    }

    /// Returns `true` when the capability is reserved but not available.
    pub const fn is_reserved(&self) -> bool {
        matches!(self.availability, Availability::Reserved)
    }
}

#[cfg(test)]
mod tests {
    use super::{Availability, Capability, CapabilityBoundary};

    #[test]
    fn distinguishes_approved_optional_capabilities() {
        let capabilities = [
            Capability::Async,
            Capability::Json,
            Capability::JsonSchema,
            Capability::Configuration,
        ];

        assert_eq!(capabilities[0], Capability::Async);
        assert_eq!(capabilities[1], Capability::Json);
        assert_eq!(capabilities[2], Capability::JsonSchema);
        assert_eq!(capabilities[3], Capability::Configuration);
        assert_ne!(Capability::Async, Capability::Json);
        assert_ne!(Capability::Json, Capability::JsonSchema);
    }

    #[test]
    fn reserved_scaffold_feature_is_not_proof_of_availability() {
        let reserved_json = CapabilityBoundary::new(Capability::Json, Availability::Reserved);

        assert_eq!(reserved_json.capability(), Capability::Json);
        assert_eq!(reserved_json.availability(), Availability::Reserved);
        assert!(!reserved_json.is_available());
        assert!(reserved_json.is_reserved());
    }

    #[test]
    fn represents_unavailable_capability_without_enabling_it() {
        let async_runtime = CapabilityBoundary::new(Capability::Async, Availability::Unavailable);

        assert_eq!(async_runtime.capability(), Capability::Async);
        assert_eq!(async_runtime.availability(), Availability::Unavailable);
        assert!(!async_runtime.is_available());
        assert!(!async_runtime.is_reserved());
    }

    #[test]
    fn represents_available_capability_explicitly() {
        let json = CapabilityBoundary::new(Capability::Json, Availability::Available);

        assert!(json.is_available());
        assert!(!json.is_reserved());
    }

    #[test]
    fn availability_states_are_distinct() {
        assert_ne!(Availability::Available, Availability::Unavailable);
        assert_ne!(Availability::Unavailable, Availability::Reserved);
        assert_ne!(Availability::Reserved, Availability::Available);
    }
}
