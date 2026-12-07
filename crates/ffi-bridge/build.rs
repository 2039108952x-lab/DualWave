fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // Ensure Android linker records `libdualwave_ffi.so` instead of build-host absolute paths in DT_NEEDED,
        // and align ELF PT_LOAD segments for Android 15/16 16KB page-size devices.
        println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libdualwave_ffi.so");
        println!("cargo:rustc-cdylib-link-arg=-Wl,-z,max-page-size=16384");
    }
}
