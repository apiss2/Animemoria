#[cfg(windows)]
mod recorder;

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    recorder::run()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("animemoria-poc-capture runs only on Windows");
    std::process::ExitCode::FAILURE
}
