//! 开机自启：只写当前用户的 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 值，
//! 不需要管理员权限，也不改写系统级配置。直接调用 Win32 注册表 API（advapi32），
//! 不启动 reg.exe，因此没有控制台窗口一闪而过的问题。
//!
//! `ZHIQIAN_TEST_RUN_KEY` 仅供自动化测试指向 HKCU 下的临时子键，绝不写进真实 Run 键。

/// 默认子键（相对 HKEY_CURRENT_USER）。
const DEFAULT_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Zhiqian";

fn run_subkey() -> String {
    match std::env::var("ZHIQIAN_TEST_RUN_KEY") {
        Ok(k) if !k.trim().is_empty() => k.trim().trim_start_matches("HKCU\\").trim_start_matches("HKEY_CURRENT_USER\\").to_string(),
        _ => DEFAULT_SUBKEY.to_string(),
    }
}

/// 当前 exe 的完整路径（带引号，兼容含空格的安装目录）。
pub fn exe_command_line() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.to_string_lossy();
    if path.is_empty() {
        None
    } else {
        Some(format!("\"{}\"", path))
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;

    type Hkey = *mut c_void;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001usize as Hkey;
    const KEY_QUERY_VALUE: u32 = 0x0001;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(hkey: Hkey, subkey: *const u16, options: u32, sam: u32, out: *mut Hkey) -> i32;
        fn RegCreateKeyExW(
            hkey: Hkey,
            subkey: *const u16,
            reserved: u32,
            class: *const u16,
            options: u32,
            sam: u32,
            sa: *const c_void,
            out: *mut Hkey,
            disposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(hkey: Hkey, name: *const u16, reserved: u32, ty: u32, data: *const u8, cb: u32) -> i32;
        fn RegQueryValueExW(
            hkey: Hkey,
            name: *const u16,
            reserved: *mut u32,
            ty: *mut u32,
            data: *mut u8,
            cb: *mut u32,
        ) -> i32;
        fn RegDeleteValueW(hkey: Hkey, name: *const u16) -> i32;
        fn RegCloseKey(hkey: Hkey) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn is_enabled() -> bool {
        let sub = wide(&run_subkey());
        let name = wide(VALUE_NAME);
        unsafe {
            let mut key: Hkey = std::ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_QUERY_VALUE, &mut key) != ERROR_SUCCESS {
                return false;
            }
            let mut ty = 0u32;
            let mut cb = 0u32;
            let rc = RegQueryValueExW(key, name.as_ptr(), std::ptr::null_mut(), &mut ty, std::ptr::null_mut(), &mut cb);
            RegCloseKey(key);
            rc == ERROR_SUCCESS && ty == REG_SZ && cb > 2
        }
    }

    pub fn set_enabled(on: bool) -> Result<(), String> {
        let sub = wide(&run_subkey());
        let name = wide(VALUE_NAME);
        unsafe {
            if on {
                let cmd = wide(&exe_command_line().ok_or_else(|| "取不到程序路径".to_string())?);
                let mut key: Hkey = std::ptr::null_mut();
                let mut disp = 0u32;
                let rc = RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    sub.as_ptr(),
                    0,
                    std::ptr::null(),
                    0,
                    KEY_SET_VALUE | KEY_QUERY_VALUE,
                    std::ptr::null(),
                    &mut key,
                    &mut disp,
                );
                if rc != ERROR_SUCCESS {
                    return Err(format!("无法打开开机自启注册表项（错误码 {}）", rc));
                }
                let bytes = std::slice::from_raw_parts(cmd.as_ptr() as *const u8, cmd.len() * 2);
                let rc = RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, bytes.as_ptr(), bytes.len() as u32);
                RegCloseKey(key);
                if rc == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err(format!("无法写入开机自启设置（错误码 {}）", rc))
                }
            } else {
                let mut key: Hkey = std::ptr::null_mut();
                let rc_open = RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_SET_VALUE | KEY_QUERY_VALUE, &mut key);
                if rc_open == ERROR_FILE_NOT_FOUND {
                    return Ok(()); // 键不存在 = 本来就没开启
                }
                if rc_open != ERROR_SUCCESS {
                    return Err(format!("无法打开开机自启注册表项（错误码 {}）", rc_open));
                }
                let rc = RegDeleteValueW(key, name.as_ptr());
                RegCloseKey(key);
                if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(format!("无法关闭开机自启（错误码 {}）", rc))
                }
            }
        }
    }
}

#[cfg(windows)]
pub use win::{is_enabled, set_enabled};

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_enabled(_on: bool) -> Result<(), String> {
    Err("仅支持 Windows".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Both tests share the process-wide ZHIQIAN_TEST_RUN_KEY variable. Without
    // serialising them, the first test can remove it mid-way through the
    // registry round-trip, redirecting that test at the real Run key.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn run_subkey_defaults_to_current_user_run_and_accepts_override() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("ZHIQIAN_TEST_RUN_KEY");
        assert_eq!(run_subkey(), DEFAULT_SUBKEY);
        assert!(exe_command_line().map(|s| s.starts_with('"') && s.ends_with('"')).unwrap_or(false));

        std::env::set_var("ZHIQIAN_TEST_RUN_KEY", r"HKCU\Software\ZhiqianTest\Run");
        assert_eq!(run_subkey(), r"Software\ZhiqianTest\Run");
        std::env::remove_var("ZHIQIAN_TEST_RUN_KEY");
    }

    #[cfg(windows)]
    #[test]
    fn registry_toggle_roundtrip_uses_isolated_test_key() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // 只动 HKCU\Software\ZhiqianTest\Run，不触碰真实 Run 键。
        std::env::set_var("ZHIQIAN_TEST_RUN_KEY", r"Software\ZhiqianTest\Run");
        // An interrupted earlier run may have left the value behind.
        if let Err(e) = set_enabled(false) {
            if e.contains("错误码 5") {
                // Some sandboxed test runners deny registry writes. Keep the
                // rest of the suite useful there; normal Windows CI exercises
                // the full round-trip below.
                eprintln!("skipping registry round-trip: test runner cannot write HKCU ({e})");
                std::env::remove_var("ZHIQIAN_TEST_RUN_KEY");
                return;
            }
            panic!("pre-clean can clear the isolated test key: {e}");
        }
        assert!(!is_enabled(), "starts disabled");
        set_enabled(true).expect("enable writes the value");
        assert!(is_enabled(), "value is visible after enabling");
        set_enabled(false).expect("disable removes the value");
        assert!(!is_enabled(), "value is gone after disabling");
        set_enabled(false).expect("disabling an absent value is a no-op");
        std::env::remove_var("ZHIQIAN_TEST_RUN_KEY");
    }
}
