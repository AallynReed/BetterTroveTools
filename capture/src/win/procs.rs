//! Which running programs are Trove, whose they are, and whether that user
//! allows recording.

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use windows_sys::Win32::Foundation::{LocalFree, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::{allowed, anyone_allowed, log, Handle};

pub struct Trove {
    pub sid: String,
    stopped: AtomicBool,
}

impl Trove {
    pub fn new(sid: String) -> Self {
        Trove { sid, stopped: AtomicBool::new(false) }
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// Trove closed, or its user opted out.
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

pub type Running = Arc<RwLock<HashMap<u32, Arc<Trove>>>>;

#[derive(Default)]
pub struct Watch {
    pub running: Running,
}

impl Watch {
    /// Doesn't even look for Trove until someone has opted in.
    pub fn refresh(&mut self) {
        let pids = match if anyone_allowed() { trove_pids() } else { Ok(Vec::new()) } {
            Ok(pids) => pids,
            Err(e) => return log(&format!("listing programs: {e}")),
        };
        let mut next = HashMap::new();
        for pid in pids {
            let known = self.running.read().unwrap().get(&pid).cloned();
            match known {
                Some(t) if allowed(&t.sid) == Some(true) => drop(next.insert(pid, t)),
                Some(_) => {}
                None => {
                    let Ok(sid) = user(pid) else { continue };
                    if allowed(&sid) == Some(true) {
                        next.insert(pid, Arc::new(Trove::new(sid)));
                    }
                }
            }
        }
        let mut running = self.running.write().unwrap();
        for (pid, trove) in running.iter() {
            if !next.contains_key(pid) {
                trove.stop();
            }
        }
        *running = next;
    }
}

fn trove_pids() -> io::Result<Vec<u32>> {
    let mut out = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = Handle(snapshot);
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot.0, &mut entry);
        while more != 0 {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if ["Trove_x64.exe", "Trove.exe"].iter().any(|t| name.eq_ignore_ascii_case(t)) {
                out.push(entry.th32ProcessID);
            }
            more = Process32NextW(snapshot.0, &mut entry);
        }
    }
    Ok(out)
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// The SID of the user running this process.
pub(super) fn current_sid() -> io::Result<String> {
    user(std::process::id())
}

/// The SID of the user running a program.
fn user(pid: u32) -> io::Result<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        let process = Handle(process);
        let mut token = std::ptr::null_mut();
        check(OpenProcessToken(process.0, TOKEN_QUERY, &mut token))?;
        let token = Handle(token);
        let (mut user, mut len) = ([0u64; 32], 0);
        check(GetTokenInformation(token.0, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut len))?;
        let mut text = std::ptr::null_mut();
        check(ConvertSidToStringSidW((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text))?;
        let n = (0..).take_while(|&i| *text.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        Ok(sid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_user_running_a_program() {
        let sid = user(std::process::id()).unwrap();
        assert!(sid.starts_with("S-1-"), "{sid}");
        assert_eq!(current_sid().unwrap(), sid);
        assert_eq!(allowed("S-1-5-21-0"), None);
        trove_pids().unwrap();
    }
}
