//! Service registry: mutable composition (`Services`) and the frozen,
//! validated registry (`FrozenServices`) used for resolution.
//!
//! Responsibilities live in submodules: [`builder`] composes and freezes,
//! [`frozen`] resolves synchronously, `async_resolution` resolves
//! asynchronously, [`entries`] holds frozen payloads, [`traits`] defines
//! descriptor/constructor contracts, and [`errors`] defines failures.

mod builder;
mod entries;
mod errors;
mod frozen;
mod trait_resolution;
mod traits;

mod async_resolution;

pub use builder::Services;
pub use errors::{ResolveError, ServiceRegistrationError, ServiceReplacementError};
pub use frozen::FrozenServices;
pub use traits::{AsyncTransientConstructor, ServiceDescriptorMetadata, SyncTransientConstructor};

pub use entries::EntryKind;
pub(crate) use entries::{BindingEntry, Entry, EntryPayload};
pub(crate) use frozen::{erased_outcome, invoke_erased_value};
