#[cfg(windows)]
mod host;

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    host::run()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("animemoria-poc-probe runs only on Windows");
    std::process::ExitCode::FAILURE
}
