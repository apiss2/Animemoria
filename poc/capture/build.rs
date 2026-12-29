use std::env;
use std::error::Error;
use std::process::Command;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    if env::var("CARGO_CFG_TARGET_OS")? != "macos" {
        return Ok(());
    }
    let selected = Command::new("xcode-select").arg("--print-path").output()?;
    if !selected.status.success() {
        return Err("xcode-select could not locate the developer directory".into());
    }
    let developer = String::from_utf8(selected.stdout)?;
    let developer = developer.trim();
    for libraries in [
        "usr/lib/swift/macosx",
        "Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/macosx",
    ] {
        let path = format!("{developer}/{libraries}");
        if std::path::Path::new(&path).is_dir() {
            println!("cargo:rustc-link-search=native={path}");
        }
    }
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    println!("cargo:rustc-link-arg=-mmacosx-version-min=15.0");
    Ok(())
}
