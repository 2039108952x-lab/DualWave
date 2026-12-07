fn main() {
    #[cfg(target_os = "windows")]
    copy_webview2_loader();
    tauri_build::build();
}

#[cfg(target_os = "windows")]
fn copy_webview2_loader() {
    use std::path::PathBuf;
    let Ok(out_dir) = std::env::var("OUT_DIR") else {
        return;
    };
    let out_path = PathBuf::from(&out_dir);
    // Walk up from target/<profile>/build/<pkg>/<hash>/out -> target/<profile>
    let Some(profile_dir) = out_path.ancestors().nth(4) else {
        return;
    };
    let build_root = profile_dir.join("build");
    let Ok(entries) = std::fs::read_dir(&build_root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with("webview2-com-sys") {
            if let Ok(sub) = std::fs::read_dir(entry.path()) {
                for s in sub.flatten() {
                    let dll = s.path().join("out").join("x64").join("WebView2Loader.dll");
                    if dll.is_file() {
                        let _ = std::fs::copy(&dll, profile_dir.join("WebView2Loader.dll"));
                        return;
                    }
                }
            }
        }
    }
}

