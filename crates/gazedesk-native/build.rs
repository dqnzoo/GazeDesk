fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "gnu" {
        // On Windows, `napi-sys` resolves all Node-API symbols dynamically from the host
        // executable (`node.exe` / `electron.exe`) via `libloading` (`napi_sys::setup()`).
        // `napi_build::setup()`'s GNU branch searches for a standalone `libnode.dll` which
        // does not exist for Electron or standard Windows Node installs.
        println!("cargo::rustc-check-cfg=cfg(napi_wasi_threads)");
        println!("cargo::rustc-check-cfg=cfg(napi_wasi_no_heap_sync)");
        return;
    }
    napi_build::setup();
}
