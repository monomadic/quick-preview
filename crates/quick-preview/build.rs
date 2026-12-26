fn main() {
    #[cfg(all(target_os = "macos", feature = "window"))]
    {
        cc::Build::new()
            .file("src/window_shim.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("quick_preview_window");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}
