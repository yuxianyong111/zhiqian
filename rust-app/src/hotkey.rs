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

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static TRIGGER_SEQ: AtomicU64 = AtomicU64::new(0);
static ENABLED: AtomicBool = AtomicBool::new(true);

/// 当前生效的键位：低 16 位放虚拟键码，高 16 位放修饰键掩码。
/// 换键位时先写这个再 bump 一个序号，让热键线程重新注册。
static COMBO: AtomicU32 = AtomicU32::new(0);
static COMBO_SEQ: AtomicU64 = AtomicU64::new(0);

/// 默认键位：`Ctrl+Shift+Space`
pub const DEFAULT_COMBO: HotkeyCombo = HotkeyCombo { ctrl: true, shift: true, alt: false, vk: 0x20 };

/// 一个全局快捷键：修饰键 + 主键虚拟码。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeyCombo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Win32 虚拟键码（`VK_*`）
    pub vk: u32,
}

impl HotkeyCombo {
    pub fn encode(&self) -> u32 {
        let mut m = 0u32;
        if self.ctrl {
            m |= 1;
        }
        if self.shift {
            m |= 2;
        }
        if self.alt {
            m |= 4;
        }
        (m << 16) | (self.vk & 0xFFFF)
    }

    pub fn decode(v: u32) -> Self {
        let m = v >> 16;
        Self { ctrl: m & 1 != 0, shift: m & 2 != 0, alt: m & 4 != 0, vk: v & 0xFFFF }
    }

    /// 修饰键总数；全局热键至少要有一个修饰键，否则会把普通按键全部吞掉。
    pub fn modifier_count(&self) -> usize {
        [self.ctrl, self.shift, self.alt].iter().filter(|b| **b).count()
    }

    /// 给人看的写法，如 `Ctrl+Shift+Space`。
    pub fn label(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        let key = vk_name(self.vk);
        parts.push(&key);
        parts.join("+")
    }

    /// 存进 settings.json 的形式，如 `Ctrl+Shift+Space`。
    pub fn to_setting(&self) -> String {
        self.label()
    }

    /// 从 settings.json 的写法解析回来；无法识别时用默认键位。
    pub fn from_setting(s: &str) -> Self {
        let raw = s.trim();
        if raw.is_empty() {
            return DEFAULT_COMBO;
        }
        let mut combo = HotkeyCombo { ctrl: false, shift: false, alt: false, vk: 0 };
        for part in raw.split('+') {
            let p = part.trim();
            let lower = p.to_ascii_lowercase();
            match lower.as_str() {
                "ctrl" | "control" => combo.ctrl = true,
                "shift" => combo.shift = true,
                "alt" => combo.alt = true,
                _ => {
                    if let Some(vk) = vk_from_name(p) {
                        combo.vk = vk;
                    }
                }
            }
        }
        if combo.vk == 0 || combo.modifier_count() == 0 {
            return DEFAULT_COMBO;
        }
        combo
    }
}

/// 主键虚拟码 → 显示名。只覆盖设置里可能录到的常见键。
pub fn vk_name(vk: u32) -> String {
    let name = match vk {
        0x20 => "Space",
        0x0D => "Enter",
        0x09 => "Tab",
        0x1B => "Esc",
        0x08 => "Backspace",
        0x2D => "Insert",
        0x2E => "Delete",
        0x24 => "Home",
        0x23 => "End",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x70 => "F1",
        0x71 => "F2",
        0x72 => "F3",
        0x73 => "F4",
        0x74 => "F5",
        0x75 => "F6",
        0x76 => "F7",
        0x77 => "F8",
        0x78 => "F9",
        0x79 => "F10",
        0x7A => "F11",
        0x7B => "F12",
        0xC0 => "`",
        0xBD => "-",
        0xBB => "=",
        0xDB => "[",
        0xDD => "]",
        0xDC => "\\",
        0xBA => ";",
        0xDE => "'",
        0xBC => ",",
        0xBE => ".",
        0xBF => "/",
        v if (0x30..=0x39).contains(&v) => return ((b'0' + (v - 0x30) as u8) as char).to_string(),
        v if (0x41..=0x5A).contains(&v) => return ((b'A' + (v - 0x41) as u8) as char).to_string(),
        _ => return format!("VK{:02X}", vk),
    };
    name.to_string()
}

fn vk_from_name(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    let fixed = match upper.as_str() {
        "SPACE" => Some(0x20),
        "ENTER" => Some(0x0D),
        "TAB" => Some(0x09),
        "ESC" | "ESCAPE" => Some(0x1B),
        "BACKSPACE" => Some(0x08),
        "INSERT" => Some(0x2D),
        "DELETE" => Some(0x2E),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" => Some(0x21),
        "PAGEDOWN" => Some(0x22),
        "LEFT" => Some(0x25),
        "UP" => Some(0x26),
        "RIGHT" => Some(0x27),
        "DOWN" => Some(0x28),
        "`" => Some(0xC0),
        "-" => Some(0xBD),
        "=" => Some(0xBB),
        "[" => Some(0xDB),
        "]" => Some(0xDD),
        "\\" => Some(0xDC),
        ";" => Some(0xBA),
        "'" => Some(0xDE),
        "," => Some(0xBC),
        "." => Some(0xBE),
        "/" => Some(0xBF),
        _ => None,
    };
    if fixed.is_some() {
        return fixed;
    }
    if upper.len() == 1 {
        let c = upper.chars().next()?;
        if c.is_ascii_digit() {
            return Some(0x30 + (c as u32 - '0' as u32));
        }
        if c.is_ascii_uppercase() {
            return Some(0x41 + (c as u32 - 'A' as u32));
        }
    }
    if let Some(n) = upper.strip_prefix('F') {
        if let Ok(n) = n.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(0x6F + n);
            }
        }
    }
    None
}

/// 换一个键位，热键线程会在下一轮消息里重新注册。返回是否真的变了。
pub fn set_combo(combo: HotkeyCombo) -> bool {
    let old = COMBO.swap(combo.encode(), Ordering::SeqCst);
    if old == combo.encode() {
        return false;
    }
    COMBO_SEQ.fetch_add(1, Ordering::SeqCst);
    #[cfg(windows)]
    imp::wake();
    true
}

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
    if ENABLED.swap(enabled, Ordering::SeqCst) == enabled {
        return;
    }
    #[cfg(windows)]
    imp::wake();
}

/// Start the hotkey thread when `enabled` is true. A no-op on non-Windows.
pub fn spawn(enabled: bool, combo: HotkeyCombo) {
    ENABLED.store(enabled, Ordering::SeqCst);
    COMBO.store(combo.encode(), Ordering::SeqCst);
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
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;

    type Hwnd = *mut c_void;

    const WM_HOTKEY: u32 = 0x0312;
    const WM_TIMER: u32 = 0x0113;
    /// 通知热键线程重新注册键位。
    const WM_APP_RELOAD: u32 = 0x8000 + 41;
    /// 保持前台窗口期内，用定时器周期性地把窗口再提一次。
    const HOLD_TIMER_ID: usize = 0x5A52;

    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_NOREPEAT: u32 = 0x4000;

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
        fn PostThreadMessageW(thread_id: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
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

    /// 热键线程的线程 id，用于投递“重新注册”消息。
    static THREAD_ID: AtomicU32 = AtomicU32::new(0);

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

    /// 把热键线程从 `GetMessage` 里叫醒，让它在循环开头重新读键位并注册。
    pub fn wake() {
        let tid = THREAD_ID.load(Ordering::SeqCst);
        if tid != 0 {
            // SAFETY: PostThreadMessageW 只投递一条消息，不转移所有权。
            unsafe {
                PostThreadMessageW(tid, WM_APP_RELOAD, 0, 0);
            }
        }
    }

    fn thread_main() {
        unsafe {
            // Create the thread message queue before anyone can post to it.
            let mut msg: Msg = std::mem::zeroed();
            PeekMessageW(&mut msg, null_mut(), 0, 0, 0);
            THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
            let mut registered_for: Option<u32> = None;
            loop {
                let wanted = if ENABLED.load(Ordering::SeqCst) {
                    Some(super::COMBO.load(Ordering::SeqCst))
                } else {
                    None
                };
                // 键位变了、或刚启用/刚禁用：先注销旧的再按新值注册
                if registered_for != wanted {
                    if registered_for.is_some() {
                        UnregisterHotKey(null_mut(), HOTKEY_ID);
                    }
                    registered_for = None;
                    if let Some(packed) = wanted {
                        let c = super::HotkeyCombo::decode(packed);
                        let mut mods = MOD_NOREPEAT;
                        if c.ctrl {
                            mods |= MOD_CONTROL;
                        }
                        if c.shift {
                            mods |= MOD_SHIFT;
                        }
                        if c.alt {
                            mods |= MOD_ALT;
                        }
                        if RegisterHotKey(null_mut(), HOTKEY_ID, mods, c.vk) != 0 {
                            registered_for = Some(packed);
                        }
                    }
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
                    // UI 线程换键位后会 post 一条空消息把这里唤醒
                    WM_APP_RELOAD => {}
                    _ => {}
                }
            }
            if registered_for.is_some() {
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
    fn combo_round_trips_through_its_setting_text() {
        for raw in ["Ctrl+Shift+Space", "Ctrl+Alt+Z", "Alt+F9", "Ctrl+Shift+K"] {
            let combo = HotkeyCombo::from_setting(raw);
            assert_eq!(combo.to_setting(), raw, "写进去再读出来应完全一致");
        }
    }

    #[test]
    fn bad_setting_text_falls_back_to_default() {
        // 缺主键、缺修饰键、纯垃圾都退回默认，不能让用户没热键可用
        assert_eq!(HotkeyCombo::from_setting(""), DEFAULT_COMBO);
        assert_eq!(HotkeyCombo::from_setting("Ctrl"), DEFAULT_COMBO);
        assert_eq!(HotkeyCombo::from_setting("Space"), DEFAULT_COMBO);
        assert_eq!(HotkeyCombo::from_setting("Ctrl+NotAKey"), DEFAULT_COMBO);
    }

    #[test]
    fn combo_encode_keeps_modifiers_and_key_apart() {
        let c = HotkeyCombo { ctrl: true, shift: false, alt: true, vk: 0x5A };
        let d = HotkeyCombo::decode(c.encode());
        assert_eq!(d, c);
        assert_eq!(c.modifier_count(), 2);
        assert_eq!(c.label(), "Ctrl+Alt+Z");
    }

    #[test]
    fn every_letter_and_function_key_maps_back() {
        for vk in [0x41u32, 0x5A, 0x30, 0x39, 0x70, 0x7B, 0x20] {
            let name = vk_name(vk);
            let parsed = HotkeyCombo::from_setting(&format!("Ctrl+{}", name));
            assert_eq!(parsed.vk, vk, "{} 应能解析回原键码", name);
        }
    }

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
