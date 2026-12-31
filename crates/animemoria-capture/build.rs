use std::env;
use std::error::Error;
use std::path::Path;
use std::process::Command;

const SWIFT_LIBRARIES: [&str; 2] = [
    "usr/lib/swift/macosx",
    "Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/macosx",
];

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    if env::var("CARGO_CFG_TARGET_OS")? == "macos" {
        link_swift(&developer_directory()?);
    }
    Ok(())
}

fn developer_directory() -> Result<String, Box<dyn Error>> {
    let selected = Command::new("xcode-select").arg("--print-path").output()?;
    if !selected.status.success() {
        return Err("xcode-select could not locate the developer directory".into());
    }
    Ok(String::from_utf8(selected.stdout)?.trim().to_owned())
}

fn link_swift(developer: &str) {
    for libraries in SWIFT_LIBRARIES {
        let path = format!("{developer}/{libraries}");
        if Path::new(&path).is_dir() {
            println!("cargo:rustc-link-search=native={path}");
        }
    }
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    println!("cargo:rustc-link-arg=-mmacosx-version-min=15.0");
}
