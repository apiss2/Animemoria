#[cfg(windows)]
mod host;
#[cfg(target_os = "macos")]
mod mac_host;

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    host::run()
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    mac_host::run()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() -> std::process::ExitCode {
    eprintln!("animemoria-poc-probe runs only on Windows and macOS");
    std::process::ExitCode::FAILURE
}
