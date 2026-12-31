#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

#[cfg(any(windows, target_os = "macos"))]
fn main() -> std::process::ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let home = match (arguments.next(), arguments.next()) {
        (None, _) => None,
        (Some(flag), Some(directory)) if flag == "--home" => Some(directory.into()),
        _ => return std::process::ExitCode::from(2),
    };
    match platform::start(home) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "resident stopped");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() -> std::process::ExitCode {
    eprintln!("animemoria-daemon has no resident UI for this system");
    std::process::ExitCode::FAILURE
}
