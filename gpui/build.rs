fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
        || std::env::var_os("CARGO_FEATURE_EDITOR").is_none()
    {
        return;
    }
    let source = "../mac/Finder/Preferences.m";
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-changed=../mac/Finder/Associations.m");
    println!("cargo:rerun-if-changed=../mac/Finder/WelcomePanel.h");
    println!("cargo:rerun-if-changed=../mac/Finder/WelcomePanel.m");
    println!("cargo:rerun-if-changed=../mac/Finder/Selection.h");
    println!("cargo:rerun-if-changed=../mac/Finder/Selection.m");
    println!("cargo:rerun-if-changed=../mac/Updates.m");
    println!("cargo:rerun-if-changed=../mac/DocumentActions.m");
    let mut native = cc::Build::new();
    if std::env::var_os("CARGO_FEATURE_DIAGNOSTICS").is_some() {
        println!("cargo:rerun-if-changed=../mac/UpdateFixture.h");
        println!("cargo:rerun-if-changed=../mac/AccessibilityReader.m");
        native.define("NRR_DIAGNOSTIC_UPDATES", None);
        native.file("../mac/AccessibilityReader.m");
    }
    native
        .file("../mac/DocumentActions.m")
        .file("../mac/Updates.m")
        .file("../mac/Finder/Selection.m")
        .file("../mac/Finder/WelcomePanel.m")
        .file("../mac/Finder/Associations.m")
        .file(source)
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .compile("finder_preferences");
    for framework in [
        "AppKit",
        "FinderSync",
        "UniformTypeIdentifiers",
        "PDFKit",
        "CoreText",
        "CoreGraphics",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
