//! Global hotkey (default `Ctrl+Shift+Space`) that summons the main window.
//!
//! Windows only delivers `WM_HOTKEY` to a thread that owns a message queue, so a
//! dedicated background thread registers the key and parks in `GetMessage`. When
//! the key fires we bring the already-running main window to the front directly
//! from that thread (the UI thread may be fully idle while hidden in the tray),
//! then raise a flag so the UI can drop focus into the editor.
//!
//! The dialog and the main window share one process, so the flag only needs to
//! cross a thread boundary — a plain atomic is enough.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use std::sync::Mutex;

static TRIGGER_SEQ: AtomicU64 = AtomicU64::new(0);
static ENABLED: AtomicBool = AtomicBool::new(true);

/// 呼出后的一小段时间内，热键线程会反复把窗口抢回前台。
///
/// 实测中 `SetForegroundWindow` 生效约 1.6 秒后，系统会把焦点交还给“本该在前台”
/// 的那个程序（企业微信、浏览器等）。用户此时若直接打字就会打到别的窗口里，
/// 所以呼出后的这个窗口期内需要持续巩固前台身份，过了窗口期就尊重用户的切换。
///
/// 注意：别人在“新建对话”“切换标签”时自己抢焦点属正常行为，这里只保证按完热键
/// 抬手就写的那几秒不会被打断，不做长期霸占。
const FOCUS_HOLD: Duration = Duration::from_millis(3500);

static HOLD_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

/// 读取并刷新“保持前台”的截止时间；返回 true 表示仍需继续抢前台。
fn hold_active() -> bool {
    let Ok(mut guard) = HOLD_UNTIL.lock() else {
        return false;
    };
    match *guard {
        Some(until) if Instant::now() < until => true,
        Some(_) => {
            *guard = None;
            false
        }
        None => false,
    }
}

/// Identifier for the registered hotkey (`'ZQ'` in hex, unlikely to collide).
const HOTKEY_ID: i32 = 0x5A51;

/// Bumped every time the hotkey (or the tray's quick-capture item) fires.
pub fn trigger_seq() -> u64 {
    TRIGGER_SEQ.load(Ordering::SeqCst)
}

/// Record a summon request without touching the window (used by the tray menu,
/// which already runs on the UI thread and can show the window itself).
pub fn bump_trigger() {
    TRIGGER_SEQ.fetch_add(1, Ordering::SeqCst);
}

/// 呼出成功后开始“保持前台”窗口期，让热键线程在接下来几秒内反复巩固前台。
fn start_focus_hold() {
    if let Ok(mut guard) = HOLD_UNTIL.lock() {
        *guard = Some(Instant::now() + FOCUS_HOLD);
    }
}

/// 用户明确离开（点击别处）时立刻结束保持，不再抢焦点。
pub fn release_focus_hold() {
    if let Ok(mut guard) = HOLD_UNTIL.lock() {
        *guard = None;
    }
}

/// Enable or disable the hotkey while the app is running.
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
}

/// Start the hotkey thread when `enabled` is true. A no-op on non-Windows.
pub fn spawn(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
    #[cfg(windows)]
    if enabled && std::env::var_os("ZHIQIAN_NO_HOTKEY").is_none() {
        imp::spawn();
    }
}

#[cfg(windows)]
mod imp {
    use super::{bump_trigger, hold_active, start_focus_hold, ENABLED, HOTKEY_ID};
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::Ordering;
    use std::thread;

    type Hwnd = *mut c_void;

    const WM_HOTKEY: u32 = 0x0312;
    const WM_TIMER: u32 = 0x0113;
    /// 保持前台窗口期内，用定时器周期性地把窗口再提一次。
    const HOLD_TIMER_ID: usize = 0x5A52;

    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_NOREPEAT: u32 = 0x4000;
    const VK_SPACE: u32 = 0x20;

    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(hwnd: Hwnd, id: i32, modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: Hwnd, id: i32) -> i32;
        fn SetTimer(hwnd: Hwnd, id: usize, elapse: u32, proc: *const c_void) -> usize;
        fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> Hwnd;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn BringWindowToTop(hwnd: Hwnd) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn SetActiveWindow(hwnd: Hwnd) -> Hwnd;
        fn GetWindowThreadProcessId(hwnd: Hwnd, process_id: *mut u32) -> u32;
        fn AttachThreadInput(attach: u32, attach_to: u32, attach_flag: i32) -> i32;
        fn GetWindow(hwnd: Hwnd, cmd: u32) -> Hwnd;
    }

    /// `GW_OWNER`: 托盘自己的隐藏窗口没有 owner，主窗口也没有，可用来确认不是自重入。
    const GW_OWNER: u32 = 4;

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Win32 refuses `SetForegroundWindow` from a background process unless it
    /// shares the foreground thread's input queue. Attaching first (then
    /// detaching) is the documented workaround and reliably raises the window.
    unsafe fn focus_attached(hwnd: Hwnd) {
        let my_tid = GetCurrentThreadId();
        let fg = GetForegroundWindow();
        let fg_tid = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, null_mut()) };
        let attached = fg_tid != 0 && fg_tid != my_tid && AttachThreadInput(my_tid, fg_tid, 1) != 0;
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        ShowWindow(hwnd, SW_SHOW);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetActiveWindow(hwnd);
        if attached {
            AttachThreadInput(my_tid, fg_tid, 0);
        }
    }

    /// 找到纸签主窗口（标题精确匹配，排除托盘那个无标题的隐藏窗口）。
    fn main_window() -> Hwnd {
        let title = wide("纸签");
        // SAFETY: title is NUL-terminated; FindWindowW does not take ownership.
        unsafe {
            let hwnd = FindWindowW(null(), title.as_ptr());
            if hwnd.is_null() || !GetWindow(hwnd, GW_OWNER).is_null() {
                return null_mut();
            }
            hwnd
        }
    }

    /// Bring the running 纸签 main window to the front. Returns false when the
    /// window cannot be found (e.g. the app is still starting up).
    pub(super) fn summon_main_window() -> bool {
        let hwnd = main_window();
        if hwnd.is_null() {
            return false;
        }
        // SAFETY: hwnd was returned by FindWindowW and is still alive.
        unsafe { focus_attached(hwnd) };
        true
    }

    /// 保持前台窗口期里的巩固动作：只在“窗口可见且确实被别人抢走了前台”时才纠正，
    /// 用户主动点去别的程序时不打扰——那种情况下窗口会失去前台，但保持期一般也已结束。
    fn reinforce_foreground() {
        let hwnd = main_window();
        if hwnd.is_null() {
            return;
        }
        // SAFETY: hwnd is a live top-level window; all calls are read-only except
        // the focus restoration itself.
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return;
            }
            if GetForegroundWindow() == hwnd {
                return;
            }
            SetForegroundWindow(hwnd);
        }
    }

    pub fn spawn() {
        let _ = thread::Builder::new().name("zhiqian-hotkey".into()).spawn(thread_main);
    }

    fn thread_main() {
        unsafe {
            // Create the thread message queue before anyone can post to it.
            let mut msg: Msg = std::mem::zeroed();
            PeekMessageW(&mut msg, null_mut(), 0, 0, 0);
            let mut registered = false;
            loop {
                if ENABLED.load(Ordering::SeqCst) {
                    if !registered {
                        registered = RegisterHotKey(null_mut(), HOTKEY_ID, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_SPACE) != 0;
                    }
                } else if registered {
                    UnregisterHotKey(null_mut(), HOTKEY_ID);
                    registered = false;
                }
                if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                    break;
                }
                match msg.message {
                    WM_HOTKEY if (msg.w_param as i32) == HOTKEY_ID => {
                        if ENABLED.load(Ordering::SeqCst) {
                            // The UI thread can be blocked or fully idle; do the
                            // foreground switch here, then let the UI know.
                            summon_main_window();
                            bump_trigger();
                            // 系统会在约 1 秒后把焦点还给“本该在前台”的程序，
                            // 这里开一个定时器在窗口期内反复巩固。
                            start_focus_hold();
                            SetTimer(null_mut(), HOLD_TIMER_ID, 120, null());
                        }
                    }
                    WM_TIMER if msg.w_param == HOLD_TIMER_ID => {
                        if hold_active() {
                            reinforce_foreground();
                        } else {
                            KillTimer(null_mut(), HOLD_TIMER_ID);
                        }
                    }
                    // 其余消息无需处理
                    _ => {}
                }
            }
            if registered {
                UnregisterHotKey(null_mut(), HOTKEY_ID);
            }
            KillTimer(null_mut(), HOLD_TIMER_ID);
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn trigger_sequence_advances_monotonically() {
        let before = trigger_seq();
        bump_trigger();
        assert!(trigger_seq() > before);
    }

    #[test]
    fn enable_flag_round_trips() {
        set_enabled(false);
        assert!(!ENABLED.load(Ordering::SeqCst));
        set_enabled(true);
        assert!(ENABLED.load(Ordering::SeqCst));
    }

    #[test]
    fn summon_is_safe_with_or_without_a_target_window() {
        // The call must never panic: a missing window returns false, an existing
        // one is raised. Either outcome is acceptable here — the test only pins
        // down that it does not touch an invalid handle.
        let _ = imp::summon_main_window();
    }
}
