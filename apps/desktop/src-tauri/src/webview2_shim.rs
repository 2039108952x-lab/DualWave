//! Embedded Microsoft-signed `WebView2Loader.dll` shim for MinGW (`x86_64-pc-windows-gnu`).
//!
//! Eliminates the hard PE import-table dependency on an adjacent `WebView2Loader.dll`,
//! allowing `dualwave-desktop.exe` to run as a true zero-dependency single-file executable
//! anywhere on Windows 10/11 (x64).
//!
//! Licensed under AGPL-3.0-or-later.

#![allow(non_snake_case, non_upper_case_globals)]

use std::ffi::c_void;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::OnceLock;

const E_FAIL: i32 = 0x8000_4005_u32 as i32;

/// Official Microsoft-signed `WebView2Loader.dll` embedded straight from `webview2-com-sys`.
static EMBEDDED_WEBVIEW2_LOADER: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/WebView2Loader.dll"));

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(lpLibFileName: *const u16) -> *mut c_void;
    fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *const c_void;
}

fn to_wide_null(path: &std::path::Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn load_library_path(path: &std::path::Path) -> usize {
    let wide = to_wide_null(path);
    unsafe { LoadLibraryW(wide.as_ptr()) as usize }
}

fn ensure_extracted_loader(dir: PathBuf) -> Option<PathBuf> {
    fs::create_dir_all(&dir).ok()?;
    let target = dir.join(format!("WebView2Loader-{}.dll", env!("CARGO_PKG_VERSION")));
    let already_valid = fs::read(&target)
        .map(|existing| existing == EMBEDDED_WEBVIEW2_LOADER)
        .unwrap_or(false);
    if !already_valid {
        let tmp = dir.join(format!("WebView2Loader.{}.tmp", std::process::id()));
        fs::write(&tmp, EMBEDDED_WEBVIEW2_LOADER).ok()?;
        if fs::rename(&tmp, &target).is_err() {
            let _ = fs::remove_file(&tmp);
            // Another instance may have raced and installed the exact same DLL.
            let ok = fs::metadata(&target)
                .map(|m| m.len() == EMBEDDED_WEBVIEW2_LOADER.len() as u64)
                .unwrap_or(false);
            if !ok {
                return None;
            }
        }
    }
    Some(target)
}

fn loader_module() -> *mut c_void {
    static MODULE: OnceLock<usize> = OnceLock::new();
    let handle = *MODULE.get_or_init(|| {
        // 1. Prefer an adjacent `WebView2Loader.dll` if user extracted the portable ZIP.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let adjacent = dir.join("WebView2Loader.dll");
                if adjacent.is_file() {
                    let h = load_library_path(&adjacent);
                    if h != 0 {
                        return h;
                    }
                }
            }
        }

        // 2. Otherwise atomically cache the embedded Microsoft-signed DLL once per version.
        let mut candidate_dirs = Vec::new();
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            candidate_dirs.push(PathBuf::from(local_app_data).join("DualWave").join("runtime"));
        }
        candidate_dirs.push(std::env::temp_dir().join("DualWave").join("runtime"));

        for dir in candidate_dirs {
            if let Some(path) = ensure_extracted_loader(dir) {
                let h = load_library_path(&path);
                if h != 0 {
                    return h;
                }
            }
        }
        0
    });
    handle as *mut c_void
}

unsafe fn resolve_symbol(name_nul: &'static [u8]) -> Option<*const c_void> {
    let h = loader_module();
    if h.is_null() {
        return None;
    }
    let sym = GetProcAddress(h, name_nul.as_ptr());
    if sym.is_null() {
        None
    } else {
        Some(sym)
    }
}

type FnCompareBrowserVersions = unsafe extern "system" fn(*const u16, *const u16, *mut i32) -> i32;
type FnCreateEnv = unsafe extern "system" fn(*mut c_void) -> i32;
type FnCreateEnvWithOptions =
    unsafe extern "system" fn(*const u16, *const u16, *mut c_void, *mut c_void) -> i32;
type FnGetVersion = unsafe extern "system" fn(*const u16, *mut *mut u16) -> i32;
type FnGetVersionWithOptions =
    unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut u16) -> i32;

#[no_mangle]
pub unsafe extern "system" fn CompareBrowserVersions(
    version1: *const u16,
    version2: *const u16,
    result: *mut i32,
) -> i32 {
    let Some(ptr) = resolve_symbol(b"CompareBrowserVersions\0") else {
        return E_FAIL;
    };
    let f: FnCompareBrowserVersions = std::mem::transmute(ptr);
    f(version1, version2, result)
}

#[no_mangle]
pub unsafe extern "system" fn CreateCoreWebView2Environment(
    environment_created_handler: *mut c_void,
) -> i32 {
    let Some(ptr) = resolve_symbol(b"CreateCoreWebView2Environment\0") else {
        return E_FAIL;
    };
    let f: FnCreateEnv = std::mem::transmute(ptr);
    f(environment_created_handler)
}

#[no_mangle]
pub unsafe extern "system" fn CreateCoreWebView2EnvironmentWithOptions(
    browser_executable_folder: *const u16,
    user_data_folder: *const u16,
    environment_options: *mut c_void,
    environment_created_handler: *mut c_void,
) -> i32 {
    let Some(ptr) = resolve_symbol(b"CreateCoreWebView2EnvironmentWithOptions\0") else {
        return E_FAIL;
    };
    let f: FnCreateEnvWithOptions = std::mem::transmute(ptr);
    f(
        browser_executable_folder,
        user_data_folder,
        environment_options,
        environment_created_handler,
    )
}

#[no_mangle]
pub unsafe extern "system" fn GetAvailableCoreWebView2BrowserVersionString(
    browser_executable_folder: *const u16,
    version_info: *mut *mut u16,
) -> i32 {
    let Some(ptr) = resolve_symbol(b"GetAvailableCoreWebView2BrowserVersionString\0") else {
        return E_FAIL;
    };
    let f: FnGetVersion = std::mem::transmute(ptr);
    f(browser_executable_folder, version_info)
}

#[no_mangle]
pub unsafe extern "system" fn GetAvailableCoreWebView2BrowserVersionStringWithOptions(
    browser_executable_folder: *const u16,
    environment_options: *mut c_void,
    version_info: *mut *mut u16,
) -> i32 {
    let Some(ptr) = resolve_symbol(b"GetAvailableCoreWebView2BrowserVersionStringWithOptions\0")
    else {
        return E_FAIL;
    };
    let f: FnGetVersionWithOptions = std::mem::transmute(ptr);
    f(browser_executable_folder, environment_options, version_info)
}

// Also expose COFF `__imp_*` indirect pointers for `dllimport` references emitted by `rustc`.
#[used]
#[no_mangle]
pub static __imp_CompareBrowserVersions: FnCompareBrowserVersions = CompareBrowserVersions;

#[used]
#[no_mangle]
pub static __imp_CreateCoreWebView2Environment: FnCreateEnv = CreateCoreWebView2Environment;

#[used]
#[no_mangle]
pub static __imp_CreateCoreWebView2EnvironmentWithOptions: FnCreateEnvWithOptions =
    CreateCoreWebView2EnvironmentWithOptions;

#[used]
#[no_mangle]
pub static __imp_GetAvailableCoreWebView2BrowserVersionString: FnGetVersion =
    GetAvailableCoreWebView2BrowserVersionString;

#[used]
#[no_mangle]
pub static __imp_GetAvailableCoreWebView2BrowserVersionStringWithOptions: FnGetVersionWithOptions =
    GetAvailableCoreWebView2BrowserVersionStringWithOptions;
