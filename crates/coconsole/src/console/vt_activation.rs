//! Windows VT activation, with save/restore (D35, #16).
//!
//! Enabling ANSI output on a Windows console mutates the console
//! mode — the one documented exception to the facade's
//! no-global-mutation rule. Mutation happens only when composition
//! owns the terminal (`Streams::process`): injected streams are
//! never behind a real console handle the facade may touch, and
//! tests must never mutate the runner's console mode. The original
//! mode is saved per handle and restored when the last facade
//! sharing the guard drops.
//!
//! This file is the workspace's single sanctioned `unsafe` site:
//! the workspace lint is `deny` (not `forbid`) so this module, and
//! only this module, may `allow(unsafe_code)` for the Win32 FFI.

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE,
        STD_OUTPUT_HANDLE, SetConsoleMode,
    };

    /// Console modes saved at activation, to restore at drop.
    ///
    /// Handles are stored as addresses (`usize`), not raw
    /// pointers, so the guard stays `Send + Sync` like the facade
    /// sharing it; the pointer is rebuilt only at the FFI call.
    pub struct VtRestore {
        saved: Vec<(usize, u32)>,
    }

    impl VtRestore {
        /// Enables VT on each styled process-owned handle, saving
        /// its previous mode first. Injected streams
        /// (`process_owned == false`) activate nothing, ever.
        pub fn enable(process_owned: bool, stdout_styled: bool, stderr_styled: bool) -> Self {
            let mut restore = Self { saved: Vec::new() };
            if !process_owned {
                return restore;
            }
            for (handle_id, styled) in [
                (STD_OUTPUT_HANDLE, stdout_styled),
                (STD_ERROR_HANDLE, stderr_styled),
            ] {
                if styled {
                    restore.enable_one(handle_id);
                }
            }
            restore
        }

        fn enable_one(&mut self, handle_id: u32) {
            // SAFETY: GetStdHandle with a standard handle id is a
            // plain query of the process's own console handles; it
            // has no preconditions beyond a valid id, listed in the
            // Win32 docs. A null/invalid handle (redirected stream)
            // is rejected before any further call.
            let handle = unsafe { GetStdHandle(handle_id) };
            if handle.is_null() || handle as usize == usize::MAX {
                return;
            }
            let mut mode = 0u32;
            // SAFETY: `handle` was just obtained from GetStdHandle
            // and checked non-null/valid above; `mode` points to a
            // live, aligned u32 that outlives the call.
            let has_mode = unsafe { GetConsoleMode(handle, &mut mode) };
            if has_mode == 0 || mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0 {
                // Not a console, or VT already on: nothing to
                // activate, and nothing of ours to restore.
                return;
            }
            // SAFETY: same validated handle as above; the mode word
            // only gains the VT bit over the value just read.
            let enabled =
                unsafe { SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) };
            if enabled != 0 {
                self.saved.push((handle as usize, mode));
            }
        }

        /// Whether any handle was activated (and will be restored).
        pub fn is_active(&self) -> bool {
            !self.saved.is_empty()
        }
    }

    impl Drop for VtRestore {
        fn drop(&mut self) {
            for (handle_addr, mode) in self.saved.iter().rev() {
                let handle = *handle_addr as HANDLE;
                // SAFETY: each handle/mode pair was saved by
                // `enable_one` from a successful
                // GetConsoleMode/SetConsoleMode sequence on this
                // process's standard handles; restoring the exact
                // saved mode word is the documented contract.
                unsafe { SetConsoleMode(handle, *mode) };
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

        pub fn is_active(&self) -> bool {
            false
        }
    }
}

#[cfg(not(windows))]
pub use stub::VtRestore;
