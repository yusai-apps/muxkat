#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(any(windows, target_os = "macos")))]
compile_error!(
    "Only the Windows and macOS platform backends are currently implemented for the `muxkat` binary. Use `muxkat-shared` for platform-independent code and tests."
);

mod app;
mod platform;

fn main() -> std::process::ExitCode {
    app::run()
}
