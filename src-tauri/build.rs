fn main() {
    println!("cargo:rerun-if-changed=src/macos.m");
    cc::Build::new()
        .file("src/macos.m")
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .compile("tamp_os");
    for name in ["AppKit", "IOKit", "UserNotifications"] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
    tauri_build::build()
}
