//! Single-instance guard. On Windows a per-session named mutex prevents two
//! copies from writing the same note folder; the second launch brings the
//! existing window to the foreground and exits.

#[cfg(windows)]
mod imp {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;

    type Handle = *mut c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attributes: *mut c_void, initial_owner: i32, name: *const u16) -> Handle;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut c_void;
        fn ShowWindow(hwnd: *mut c_void, cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    }

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_RESTORE: i32 = 9;

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub struct InstanceGuard {
        handle: Handle,
    }

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                // SAFETY: handle was returned by CreateMutexW and is closed once.
                unsafe {
                    CloseHandle(self.handle);
                }
            }
        }
    }

    pub fn acquire(name: &str, focus_existing: bool) -> Option<InstanceGuard> {
        let name_w = wide(name);
        // SAFETY: name_w is NUL-terminated and lives for the call.
        let handle = unsafe { CreateMutexW(null_mut(), 0, name_w.as_ptr()) };
        if handle.is_null() {
            // If the mutex cannot be created, fail open: saving notes matters
            // more than the single-instance nicety.
            return Some(InstanceGuard { handle });
        }
        // SAFETY: GetLastError has no preconditions.
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already_exists {
            // SAFETY: handle is non-null and owned by this call.
            unsafe {
                CloseHandle(handle);
            }
            if focus_existing {
                focus_main_window();
            }
            return None;
        }
        Some(InstanceGuard { handle })
    }

    fn focus_main_window() {
        let title = wide("纸签");
        // SAFETY: title is NUL-terminated; FindWindowW does not take ownership.
        unsafe {
            let hwnd = FindWindowW(null_mut(), title.as_ptr());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(windows)]
pub use imp::InstanceGuard;

#[cfg(not(windows))]
pub struct InstanceGuard;

/// Returns a guard when this is the only instance. Returns `None` when another
/// instance already holds the mutex (the existing window is focused on Windows).
pub fn acquire(name: &str) -> Option<InstanceGuard> {
    #[cfg(windows)]
    {
        imp::acquire(name, true)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        Some(InstanceGuard)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn second_holder_is_rejected_until_first_is_dropped() {
        let name = format!("Local\\ZhiqianUnitTest-{}", std::process::id());
        let first = imp::acquire(&name, false);
        assert!(first.is_some());
        let second = imp::acquire(&name, false);
        assert!(second.is_none());
        drop(first);
        let third = imp::acquire(&name, false);
        assert!(third.is_some());
    }
}
