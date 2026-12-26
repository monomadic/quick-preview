fn main() {
    #[cfg(target_os = "macos")]
    {
        cc::Build::new()
            .file("src/window_shim.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("quick_preview_window");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}
