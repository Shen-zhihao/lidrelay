use std::{env, ffi::OsStr, fs, path::PathBuf, process::Command};

const SWIFT_SOURCE_DIRECTORIES: &[&str] = &[
    "../native/macos/Sources/RelayNestNative/App",
    "../native/macos/Sources/RelayNestNative/Shared",
];

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        build_macos_bridge();
    }
    tauri_build::build();
}

fn build_macos_bridge() {
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        other => panic!("Unsupported macOS architecture: {other:?}"),
    };
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo did not provide OUT_DIR"));
    let sdk = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
        .expect("Could not locate the macOS SDK with xcrun");
    assert!(sdk.status.success(), "xcrun could not locate the macOS SDK");
    let sdk_path = String::from_utf8(sdk.stdout).expect("macOS SDK path is not UTF-8");
    let sdk_path = PathBuf::from(sdk_path.trim());
    let swift_sdk_libraries = sdk_path.join("usr/lib/swift");

    let mut sources = Vec::new();
    for directory in SWIFT_SOURCE_DIRECTORIES {
        println!("cargo:rerun-if-changed={directory}");
        for entry in fs::read_dir(directory).expect("Could not read the macOS bridge sources") {
            let path = entry
                .expect("Could not read a macOS bridge source entry")
                .path();
            if path.extension() == Some(OsStr::new("swift")) {
                sources.push(path);
            }
        }
    }
    sources.sort_unstable();
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    println!("cargo:rerun-if-env-changed=SDKROOT");

    let result = Command::new("xcrun")
        .args([
            "--sdk",
            "macosx",
            "swiftc",
            "-swift-version",
            "5",
            "-target",
        ])
        .arg(format!("{arch}-apple-macosx26.0"))
        .arg("-sdk")
        .arg(sdk_path)
        .args([
            "-O",
            "-emit-library",
            "-static",
            "-whole-module-optimization",
            "-module-name",
            "RelayNestNative",
        ])
        .args(sources)
        .arg("-o")
        .arg(out_dir.join("librelaynest_native.a"))
        .status()
        .expect("Could not run the Swift compiler");
    assert!(result.success(), "Swift failed to compile the macOS bridge");

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!(
        "cargo:rustc-link-search=native={}",
        swift_sdk_libraries.display()
    );
    println!("cargo:rustc-link-lib=static=relaynest_native");
}
