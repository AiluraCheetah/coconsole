//! Windows VT activation, with save/restore (D35, #16).
//!
//! Enabling ANSI output on a Windows console mutates the console
//! mode — the one documented exception to the facade's
//! no-global-mutation rule. Mutation happens only when composition
//! owns the terminal (`Streams::process`): injected streams are
//! never behind a real console handle the facade may touch, and
//! the test suite runs on injected streams, which never activate.
//! Each activated handle is registered process-wide with a
//! reference count and its saved mode, restored when the last
//! holder drops — so one facade dropping never disables VT under
//! another still-live facade.
//!
//! This file is the workspace's single sanctioned `unsafe` site:
//! the workspace lint is `deny` (not `forbid`) so this module, and
//! only this module, may `allow(unsafe_code)` for the Win32 FFI.

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::{
        collections::BTreeMap,
        sync::{Mutex, MutexGuard, OnceLock},
    };

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE,
        STD_OUTPUT_HANDLE, SetConsoleMode,
    };

    /// One handle's saved mode and live holder count.
    struct Registration {
        saved_mode: u32,
        holders: usize,
    }

    /// Process-wide registry of activated handles, keyed by handle
    /// address. The first holder saves the mode and sets the VT
    /// bit; later holders only increment the count, and the saved
    /// mode is restored when the count reaches zero — so dropping
    /// one facade never disables VT under another live facade,
    /// and a derived facade can register handles its base facade
    /// left unactivated.
    fn registry() -> &'static Mutex<BTreeMap<usize, Registration>> {
        static REGISTRY: OnceLock<Mutex<BTreeMap<usize, Registration>>> = OnceLock::new();
        REGISTRY.get_or_init(|| Mutex::new(BTreeMap::new()))
    }

    fn lock_registry() -> MutexGuard<'static, BTreeMap<usize, Registration>> {
        registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// This facade's VT registrations. Handles are stored as
    /// addresses (`usize`), not raw pointers, so the guard stays
    /// `Send + Sync` like the facade sharing it; the pointer is
    /// rebuilt only at the FFI call.
    pub struct VtRestore {
        held: Vec<usize>,
    }

    impl VtRestore {
        /// Registers each styled process-owned handle, enabling VT
        /// on first registration. Injected streams
        /// (`process_owned == false`) register nothing, ever.
        pub fn enable(process_owned: bool, stdout_styled: bool, stderr_styled: bool) -> Self {
            let mut guard = Self { held: Vec::new() };
            if !process_owned {
                return guard;
            }
            for (handle_id, styled) in [
                (STD_OUTPUT_HANDLE, stdout_styled),
                (STD_ERROR_HANDLE, stderr_styled),
            ] {
                if styled {
                    guard.acquire(handle_id);
                }
            }
            guard
        }

        fn acquire(&mut self, handle_id: u32) {
            // SAFETY: GetStdHandle with a standard handle id is a
            // plain query of the process's own console handles; it
            // has no preconditions beyond a valid id, listed in the
            // Win32 docs. A null/invalid handle (redirected stream)
            // is rejected before any further call.
            let handle = unsafe { GetStdHandle(handle_id) };
            if handle.is_null() || handle as usize == usize::MAX {
                return;
            }
            let addr = handle as usize;
            if self.held.contains(&addr) {
                return;
            }
            let mut mode = 0u32;
            // SAFETY: `handle` was just obtained from GetStdHandle
            // and checked non-null/valid above; `mode` points to a
            // live, aligned u32 that outlives the call.
            let has_mode = unsafe { GetConsoleMode(handle, &mut mode) };
            if has_mode == 0 {
                // Not a console (redirected stream): nothing to do.
                return;
            }
            let mut registrations = lock_registry();
            if let Some(entry) = registrations.get_mut(&addr) {
                // Another live facade already activated this
                // handle: join it instead of saving again.
                entry.holders += 1;
                self.held.push(addr);
                return;
            }
            if mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING == 0 {
                // SAFETY: same validated handle as above; the mode
                // word only gains the VT bit over the value just
                // read, under the registry lock so no concurrent
                // registration can interleave.
                let enabled =
                    unsafe { SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) };
                if enabled == 0 {
                    return;
                }
            }
            // VT already on (set by the host, not by us): still
            // register, with the current mode as the saved word,
            // so the last release restores exactly what we found.
            registrations.insert(
                addr,
                Registration {
                    saved_mode: mode,
                    holders: 1,
                },
            );
            self.held.push(addr);
        }

        /// Whether this guard holds any registration.
        #[cfg(test)]
        pub fn is_active(&self) -> bool {
            !self.held.is_empty()
        }
    }

    impl Drop for VtRestore {
        fn drop(&mut self) {
            let mut registrations = lock_registry();
            for addr in self.held.iter().rev() {
                let is_last_holder = match registrations.get_mut(addr) {
                    Some(entry) => {
                        entry.holders -= 1;
                        entry.holders == 0
                    }
                    None => false,
                };
                if is_last_holder && let Some(entry) = registrations.remove(addr) {
                    let handle = *addr as HANDLE;
                    // SAFETY: each address/mode pair was saved
                    // by `acquire` from a successful
                    // GetConsoleMode/SetConsoleMode sequence on
                    // this process's standard handles; restoring
                    // the exact saved mode word once the last
                    // holder drops is the documented contract.
                    unsafe { SetConsoleMode(handle, entry.saved_mode) };
                }
            }
        }
    }
}

#[cfg(windows)]
pub use windows::VtRestore;

#[cfg(not(windows))]
mod stub {
    /// Non-Windows stub: VT activation is a Windows console-mode
    /// concern; elsewhere ANSI needs no enabling.
    pub struct VtRestore;

    impl VtRestore {
        pub fn enable(_process_owned: bool, _stdout: bool, _stderr: bool) -> Self {
            Self
        }

        #[cfg(test)]
        pub fn is_active(&self) -> bool {
            false
        }
    }
}

#[cfg(not(windows))]
pub use stub::VtRestore;
