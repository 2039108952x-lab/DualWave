fn main() {
    #[cfg(target_os = "windows")]
    prepare_webview2_loader();
    tauri_build::build();
}

#[cfg(target_os = "windows")]
fn prepare_webview2_loader() {
    use std::path::PathBuf;
    let Ok(out_dir) = std::env::var("OUT_DIR") else {
        return;
    };
    let out_path = PathBuf::from(&out_dir);
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let raw_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".into());
    let target_arch = match raw_arch.as_str() {
        "x86_64" | "arm64ec" => "x64",
        "x86" => "x86",
        "aarch64" => "arm64",
        other => other,
    };

    // Walk up from target/<profile>/build/<pkg>/<hash>/out -> target/<profile>
    let Some(profile_dir) = out_path.ancestors().nth(4) else {
        return;
    };
    let build_root = profile_dir.join("build");
    let mut found_dll: Option<PathBuf> = None;
    if let Ok(entries) = std::fs::read_dir(&build_root) {
        let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("webview2-com-sys") {
                let direct = entry
                    .path()
                    .join("out")
                    .join(target_arch)
                    .join("WebView2Loader.dll");
                let candidates = if direct.is_file() {
                    vec![direct]
                } else {
                    std::fs::read_dir(entry.path())
                        .ok()
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|s| s.path().join("out").join(target_arch).join("WebView2Loader.dll"))
                        .filter(|p| p.is_file())
                        .collect()
                };
                for dll in candidates {
                    let mtime = std::fs::metadata(&dll)
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    if newest.as_ref().is_none_or(|(t, _)| mtime >= *t) {
                        newest = Some((mtime, dll));
                    }
                }
            }
        }
        found_dll = newest.map(|(_, p)| p);
    }

    if let Some(dll) = found_dll {
        println!("cargo:rerun-if-changed={}", dll.display());
        let _ = std::fs::copy(&dll, out_path.join("WebView2Loader.dll"));
        let _ = std::fs::copy(&dll, profile_dir.join("WebView2Loader.dll"));
    } else {
        panic!(
            "WebView2Loader.dll for arch `{target_arch}` not found under {}",
            build_root.display()
        );
    }

    // On MinGW/GNU toolchains `webview2-com-sys` normally links `WebView2Loader.dll` dynamically,
    // which prevents distributing a true standalone single-file `.exe`. Place valid empty archives
    // ahead of `webview2-com-sys`'s search path so `ld` binds the 5 WebView2 loader entrypoints to
    // our embedded-DLL shim (`src/webview2_shim.rs`) with zero external DLL import table entries.
    if target_env != "msvc" {
        let shim_dir = out_path.join("wv2_shim");
        let _ = std::fs::create_dir_all(&shim_dir);
        const EMPTY_AR: &[u8] = b"!<arch>\n";
        let _ = std::fs::write(shim_dir.join("libWebView2Loader.dll.a"), EMPTY_AR);
        let _ = std::fs::write(shim_dir.join("WebView2Loader.dll.lib"), EMPTY_AR);
        println!("cargo:rustc-link-search=native={}", shim_dir.display());
    }
}

