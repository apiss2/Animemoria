#[cfg(target_os = "macos")]
mod mac_recorder;
#[cfg(windows)]
mod recorder;

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    recorder::run()
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    mac_recorder::run()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() -> std::process::ExitCode {
    eprintln!("animemoria-poc-capture runs only on Windows and macOS");
    std::process::ExitCode::FAILURE
}
