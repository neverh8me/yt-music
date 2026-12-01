fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("compile ui/app.slint");
    // The shared modules from src-tauri/src check these cfgs (tauri-build sets `desktop`/`mobile`
    // for the Tauri app); `ytm_native` drops the webview JS-solver runner (jsplayer.rs).
    println!("cargo::rustc-check-cfg=cfg(desktop)");
    println!("cargo::rustc-check-cfg=cfg(mobile)");
    println!("cargo::rustc-check-cfg=cfg(ytm_native)");
    println!("cargo::rustc-cfg=desktop");
    println!("cargo::rustc-cfg=ytm_native");
}
