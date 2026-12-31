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
use animemoria_daemon::Command;

#[cfg(any(windows, target_os = "macos"))]
fn main() -> std::process::ExitCode {
    match animemoria_daemon::command(std::env::args_os().skip(1)) {
        Ok(Command::Resident { home }) => finished(platform::start(home)),
        Ok(Command::DeleteTelemetry { home }) => delete(home.as_deref()),
        Err(_) => std::process::ExitCode::from(2),
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn delete(home: Option<&std::path::Path>) -> std::process::ExitCode {
    platform::attach_console();
    match animemoria_daemon::delete_telemetry(home) {
        Ok(()) => {
            println!("統計データを削除しました");
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("統計データを削除できません: {error}");
            std::process::ExitCode::FAILURE
        }
    }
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
