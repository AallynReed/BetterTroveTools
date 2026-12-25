#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    btt_capture::win::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The capture service runs on Windows only.");
}
