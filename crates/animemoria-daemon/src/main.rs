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
    let Ok(home) = animemoria_daemon::home_argument(std::env::args_os().skip(1)) else {
        return std::process::ExitCode::from(2);
    };
    finished(platform::start(home))
}

#[cfg(any(windows, target_os = "macos"))]
fn finished(result: Result<(), Box<dyn std::error::Error>>) -> std::process::ExitCode {
    match result {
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
