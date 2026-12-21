//! One copy at a time: a second launch hands its `btt://` link (or a plain "show") to the
//! first and leaves. Names differ from the Tauri app's so both can be installed.

use crate::host::{push, Event};

const SHOW: &str = "show";

fn message() -> String {
    std::env::args().find(|a| a.starts_with("btt://")).unwrap_or_else(|| SHOW.to_string())
}

/// Separates profiles: with `BTT_DATA_DIR` set, a hash of that folder joins the lock and pipe
/// names, so a scratch profile runs beside the real one.
fn profile_suffix() -> String {
    let Some(dir) = std::env::var_os(btt_core::paths::DATA_DIR_ENV_VAR).filter(|d| !d.is_empty()) else { return String::new() };
    let _ = std::fs::create_dir_all(&dir);
    let path = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.into());
    format!("-{:016x}", fnv(path.to_string_lossy().to_lowercase().as_bytes()))
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn received(text: &str) {
    let text = text.trim();
    if text.starts_with("btt://") {
        push(Event::DeepLink(text.to_string()));
    }
    push(Event::Show);
}

/// True when another copy is running and took the hand-off; the caller should exit.
pub fn hand_off(restarted: bool) -> bool {
    imp::hand_off(restarted)
}

pub fn listen() {
    imp::listen();
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::io::Write;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
    use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn pipe_name() -> String {
        let user = std::env::var("USERNAME").unwrap_or_default();
        format!(r"\\.\pipe\BetterTroveToolsNative-{user}{}", profile_suffix())
    }

    pub fn hand_off(restarted: bool) -> bool {
        // A restart waits for the copy that started it to leave.
        for _ in 0..if restarted { 150 } else { 1 } {
            let taken = unsafe {
                let mutex = CreateMutexW(std::ptr::null(), 0, wide(&format!("Local\\BetterTroveToolsNative{}", profile_suffix())).as_ptr());
                let exists = GetLastError() == ERROR_ALREADY_EXISTS;
                if exists && !mutex.is_null() {
                    CloseHandle(mutex);
                }
                exists
            };
            if !taken {
                return false;
            }
            if restarted {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        match std::fs::OpenOptions::new().write(true).open(pipe_name()) {
            Ok(mut pipe) => {
                let _ = pipe.write_all(message().as_bytes());
                eprintln!("instance: handed off to the copy already running");
            }
            Err(e) => eprintln!("instance: another copy is running but could not be reached: {e}"),
        }
        true
    }

    pub fn listen() {
        let name = wide(&pipe_name());
        let _ = std::thread::Builder::new().name("instance-pipe".into()).spawn(move || loop {
            let pipe = unsafe { CreateNamedPipeW(name.as_ptr(), PIPE_ACCESS_INBOUND, PIPE_TYPE_BYTE | PIPE_WAIT, PIPE_UNLIMITED_INSTANCES, 0, 4096, 0, std::ptr::null()) };
            if pipe == INVALID_HANDLE_VALUE {
                crate::log::warn("instance", "the hand-off pipe could not be created");
                return;
            }
            unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) };
            let mut text = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                let mut read = 0u32;
                let ok = unsafe { ReadFile(pipe, buf.as_mut_ptr(), buf.len() as u32, &mut read, std::ptr::null_mut()) };
                if ok == 0 || read == 0 {
                    break;
                }
                text.extend_from_slice(&buf[..read as usize]);
            }
            unsafe {
                DisconnectNamedPipe(pipe);
                CloseHandle(pipe);
            }
            received(&String::from_utf8_lossy(&text));
        });
    }
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    fn socket() -> PathBuf {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        dir.join(format!("better-trove-tools-native{}.sock", profile_suffix()))
    }

    pub fn hand_off(restarted: bool) -> bool {
        for _ in 0..if restarted { 150 } else { 1 } {
            match UnixStream::connect(socket()) {
                Ok(mut s) if !restarted => {
                    let _ = s.write_all(message().as_bytes());
                    eprintln!("instance: handed off to the copy already running");
                    return true;
                }
                Ok(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
                Err(_) => return false,
            }
        }
        true
    }

    pub fn listen() {
        let path = socket();
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(l) => l,
            Err(e) => {
                crate::log::warn("instance", format!("the hand-off socket could not be created: {e}"));
                return;
            }
        };
        let _ = std::thread::Builder::new().name("instance-socket".into()).spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut text = String::new();
                let _ = stream.read_to_string(&mut text);
                received(&text);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fnv_matches_the_reference() {
        assert_eq!(super::fnv(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(super::fnv(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
