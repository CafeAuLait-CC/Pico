fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    println!("cargo:rerun-if-changed=macos/subject.m");
    println!("cargo:rerun-if-changed=macos/interface.m");
    println!("cargo:rustc-link-lib=framework=AppKit");
    cc::Build::new()
        .file("macos/interface.m")
        .file("macos/subject.m")
        .flag("-fobjc-arc")
        .flag("-fobjc-exceptions")
        .flag("-mmacosx-version-min=13.0")
        .compile("pico_subject");
    for name in ["Foundation", "Vision", "CoreVideo", "CoreGraphics"] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
}
