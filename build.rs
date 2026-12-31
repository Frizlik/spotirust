fn main() {
    println!("cargo:rerun-if-changed=src/ios_auth.m");
    println!("cargo:rerun-if-env-changed=CINEMA_PROVIDERS_URL");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "ios" {
        cc::Build::new()
            .file("src/ios_auth.m")
            .flag("-fobjc-arc")
            .compile("spotirust_ios_auth");

        println!("cargo:rustc-link-lib=framework=UIKit");
        println!("cargo:rustc-link-lib=framework=WebKit");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=AVFoundation");
        println!("cargo:rustc-link-lib=framework=AVKit");
        println!("cargo:rustc-link-lib=framework=CoreMedia");
        println!("cargo:rustc-link-lib=framework=MediaPlayer");
    }
}
