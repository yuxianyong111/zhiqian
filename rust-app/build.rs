//! Embeds `assets/app.ico` into the Windows executable when `windres`
//! (GNU binutils / MinGW) is available. If it is missing the build still
//! succeeds: the window icon and tray icon are created at runtime from the
//! bundled raw RGBA assets (see `src/assets.rs` and `src/tray.rs`).
//!
//! `windres` normally preprocesses the `.rc` with `gcc -E`. For lean GNU
//! toolchains that ship `windres` but no `gcc`, we fall back to a tiny batch
//! pass-through preprocessor (the `.rc` has no directives) so the icon still
//! gets embedded.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_tool(name: &str) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let guesses = [
        std::env::temp_dir().join("zhiqian-build/binutils/mingw64/bin").join(name),
        PathBuf::from("C:/msys64/mingw64/bin").join(name),
        PathBuf::from("C:/msys64/ucrt64/bin").join(name),
        PathBuf::from("C:/msys64/clang64/bin").join(name),
    ];
    guesses.into_iter().find(|p| p.is_file())
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(windres) = find_tool("windres.exe").or_else(|| find_tool("windres")) else {
        println!("cargo:warning=windres not found; the exe icon is not embedded (runtime icons still work)");
        return;
    };
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let res_out = out_dir.join("zhiqian_app_icon.res");
    // Use an ASCII-only scratch dir: windres + cmd.exe do not cope well with
    // non-ASCII working directories.
    let work = out_dir.join("rc_work");
    let _ = fs::remove_dir_all(&work);
    if fs::create_dir_all(&work).is_err() {
        println!("cargo:warning=cannot create resource work dir; the exe icon is not embedded");
        return;
    }
    let icon = work.join("app.ico");
    let rc = work.join("app.rc");
    if fs::copy("assets/app.ico", &icon).is_err()
        || fs::write(&rc, "1 ICON \"app.ico\"\n").is_err()
    {
        println!("cargo:warning=cannot stage icon for windres; the exe icon is not embedded");
        return;
    }

    let mut cmd = Command::new(&windres);
    cmd.current_dir(&work)
        .arg("-i")
        .arg("app.rc")
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg("zhiqian_app_icon.res");

    if find_tool("gcc.exe").is_none() && find_tool("gcc").is_none() {
        // windres will look up `gcc` through PATH to preprocess the .rc file.
        let shim = work.join("gcc.bat");
        let body = "@echo off\r\nfor %%A in (%*) do set \"LAST=%%~A\"\r\ntype \"%LAST%\"\r\n";
        if fs::write(&shim, body).is_ok() {
            let old_path = std::env::var_os("PATH").unwrap_or_default();
            let mut paths = vec![work.clone()];
            paths.extend(std::env::split_paths(&old_path));
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
        }
    }

    let ok = matches!(cmd.status(), Ok(s) if s.success());
    if ok {
        match fs::copy(work.join("zhiqian_app_icon.res"), &res_out) {
            Ok(_) => println!("cargo:rustc-link-arg-bin=zhiqian={}", res_out.display()),
            Err(_) => println!("cargo:warning=cannot copy compiled resource; the exe icon is not embedded"),
        }
    } else {
        println!("cargo:warning=windres failed; the exe icon is not embedded (runtime icons still work)");
    }
    let _ = Path::new(&work);
}
