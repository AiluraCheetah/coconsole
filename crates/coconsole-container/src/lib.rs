//! Parser-neutral service descriptor contracts and declarative composition.
//!
//! [`Services`] records generated declarations only. [`Services::freeze`]
//! consumes the composition into a [`FrozenServices`] registry whose sealed
//! lookups expose the same descriptors. No constructor runs during registration
//! or freeze, and the mutable composition has no resolution path.
mod binding;
mod erased_error;
mod graph;
mod invocation;
mod optional;
mod singleton_slot;
mod wait_edges;

pub use binding::failure::{
    CaptureConstructorFailure, ConstructorFailure, ConstructorFailureValue, TraitResolveError,
};
#[doc(hidden)]
pub use binding::generated::{
    GeneratedBinding, erase_binding, erase_binding_async, erase_binding_none, generated_binding,
    generated_binding_with_async,
};
pub use graph::{DependencyGraph, DependencyGraphError, DependencyNode};
pub use invocation::{
    TypedAsyncServiceInvoker, TypedInvokeError, TypedServiceInvoker, erase_trait_resolution_error,
};

mod descriptor;
mod identity;
mod request;

pub use descriptor::{ConstructorMode, DependencyKind, ServiceDescriptor, ServiceLifetime};
pub use erased_error::*;
pub use identity::{ServiceIdentity, ServiceIdentityRef};
pub use invocation::{
    ErasedAsyncFuture, ErasedAsyncServiceInvoker, ErasedInvokeError, ErasedServiceInvoker,
    Invocation,
};
pub use registry::{ServiceRegistrationError, ServiceReplacementError};
pub use request::{DependencyOwnership, DependencyRequest, UnknownDependency};

mod registry;
pub use registry::*;
