fn main() {
    // The names of the symbols depend on the features of this crate. The packager turns
    // the diagnostics code on here instead, so that a test copy has the functions of the
    // released application under the same names and one list can order both.
    println!("cargo:rerun-if-env-changed=NRR_DIAGNOSTICS");
    let diagnostics = std::env::var_os("CARGO_FEATURE_DIAGNOSTICS").is_some()
        || std::env::var_os("NRR_DIAGNOSTICS").is_some_and(|value| value == "1");
    if diagnostics {
        println!("cargo:rustc-cfg=feature=\"diagnostics\"");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
        || std::env::var_os("CARGO_FEATURE_EDITOR").is_none()
    {
        return;
    }
    // Functions that run together share pages when the linker gets their order.
    println!("cargo:rerun-if-env-changed=NRR_ORDER_FILE");
    if let Some(order) = std::env::var_os("NRR_ORDER_FILE") {
        // The linker only warns about a list it cannot open.
        assert!(
            std::path::Path::new(&order).is_file(),
            "NRR_ORDER_FILE names no file: {}",
            order.display()
        );
        println!("cargo:rerun-if-changed={}", order.display());
        // Not -Wl, which would split a path at its commas.
        for argument in ["-Xlinker", "-order_file", "-Xlinker"] {
            println!("cargo:rustc-link-arg-bins={argument}");
        }
        println!("cargo:rustc-link-arg-bins={}", order.display());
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
    if diagnostics {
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
