//! The Windows side: the service, its installer, and what the app needs to
//! control both.

mod install;
mod net;
mod procs;
mod service;

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use windows_service::service::{ServiceAccess, ServiceState};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramData, FOLDERID_ProgramFiles, IsUserAnAdmin, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub const EXE: &str = "BetterTroveToolsCapture.exe";
const SERVICE: &str = "BetterTroveToolsCapture";
const NAME: &str = "Better Trove Tools Capture";

pub fn main() -> ExitCode {
    let done = match std::env::args().nth(1).as_deref() {
        Some("service") => service::start(),
        Some("install") => install::install(),
        Some("uninstall") if unsafe { IsUserAnAdmin() } == 0 => elevated(&std::env::current_exe().unwrap_or_default(), "uninstall").map_err(Into::into),
        Some("uninstall") => install::uninstall(),
        _ => return ExitCode::from(2),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log(&format!("{e:#}"));
            ExitCode::FAILURE
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Missing,
    Stopped,
    Running,
}

pub fn status() -> Status {
    let state = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .and_then(|m| m.open_service(SERVICE, ServiceAccess::QUERY_STATUS))
        .and_then(|s| s.query_status());
    match state {
        Ok(s) if s.current_state == ServiceState::Running => Status::Running,
        Ok(_) => Status::Stopped,
        Err(_) => Status::Missing,
    }
}

/// Whether the installed service is the one in `bundled`.
pub fn is_current(bundled: &Path) -> bool {
    let read = |p: &Path| std::fs::read(p).ok();
    installed_exe().ok().and_then(|p| read(&p)).is_some_and(|b| Some(b) == read(bundled))
}

/// Installs or updates the service from `bundled`, after a UAC prompt.
/// `ErrorKind::PermissionDenied` when the user declines it.
pub fn install_elevated(bundled: &Path) -> io::Result<()> {
    elevated(bundled, "install")
}

/// Records the current user's choice, as a file named by their SID that the
/// SYSTEM service can read. Until it says `true` the service ignores their
/// Trove, and `false` makes it delete what it still holds. The service's
/// installer creates the folder and lets each user write only their own file.
pub fn set_allowed(allowed: bool) -> io::Result<()> {
    let file = consent_dir()?.join(procs::current_sid()?);
    match std::fs::write(&file, if allowed { "1" } else { "0" }) {
        // No folder means nothing to opt out of yet; the installer makes it.
        Err(e) if !allowed && e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// The current user's choice, `None` when they have not made one.
pub fn choice() -> Option<bool> {
    read_choice(&consent_dir().ok()?, &procs::current_sid().ok()?)
}

/// A user's choice, `None` when they have not made one.
fn allowed(sid: &str) -> Option<bool> {
    read_choice(&consent_dir().ok()?, sid)
}

/// One consent file: `Some(true)` opted in, `Some(false)` opted out, `None` absent.
fn read_choice(dir: &Path, sid: &str) -> Option<bool> {
    std::fs::read(dir.join(sid)).ok().map(|b| b.first() == Some(&b'1'))
}

/// Whether any user has opted in.
fn anyone_allowed() -> bool {
    consent_dir().is_ok_and(|dir| anyone_allowed_in(&dir))
}

fn anyone_allowed_in(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().any(|e| e.file_name().to_str().is_some_and(|sid| read_choice(dir, sid) == Some(true)))
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

/// From Windows itself: an elevated process inherits environment variables an
/// ordinary user can set.
fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    let mut raw = std::ptr::null_mut();
    unsafe {
        let hr = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut raw);
        let path = (hr >= 0).then(|| {
            let len = (0..).take_while(|&i| *raw.add(i) != 0).count();
            OsString::from_wide(std::slice::from_raw_parts(raw, len)).into()
        });
        CoTaskMemFree(raw.cast());
        path.ok_or_else(|| io::Error::from_raw_os_error(hr))
    }
}

fn system32() -> io::Result<PathBuf> {
    let mut buf = [0u16; 260];
    match unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize {
        n if n > 0 && n < buf.len() => Ok(OsString::from_wide(&buf[..n]).into()),
        _ => Err(io::Error::last_os_error()),
    }
}

fn installed_exe() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_ProgramFiles)?.join(NAME).join(EXE))
}

/// LocalSystem's own profile: only SYSTEM and administrators can open it.
fn data_dir() -> io::Result<PathBuf> {
    Ok(system32()?.join(r"config\systemprofile\AppData\Local").join(NAME))
}

/// Where each user's opt-in file lives: machine-wide, so the SYSTEM service and
/// any signed-in user read the same bytes, unlike a per-user registry hive.
fn consent_dir() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_ProgramData)?.join(NAME).join("consent"))
}

fn log(line: &str) {
    use std::io::Write;
    let Ok(dir) = data_dir() else { return };
    let path = dir.join("service.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {line}", crate::spool::now());
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn elevated(exe: &Path, args: &str) -> io::Result<()> {
    let (verb, file, args) = (wide("runas"), wide(exe), wide(args));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    const ERROR_CANCELLED: i32 = 1223;
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            let e = io::Error::last_os_error();
            return Err(if e.raw_os_error() == Some(ERROR_CANCELLED) { io::ErrorKind::PermissionDenied.into() } else { e });
        }
        let process = Handle(info.hProcess);
        WaitForSingleObject(process.0, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(process.0, &mut code);
        if code == 0 { Ok(()) } else { Err(io::Error::other(format!("{EXE} ended with {code}"))) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_file_consent() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = ("S-1-5-21-7", "S-1-5-21-8");
        assert_eq!(read_choice(dir.path(), a), None);
        assert!(!anyone_allowed_in(dir.path()));
        std::fs::write(dir.path().join(a), "1").unwrap();
        std::fs::write(dir.path().join(b), "0").unwrap();
        assert_eq!(read_choice(dir.path(), a), Some(true));
        assert_eq!(read_choice(dir.path(), b), Some(false));
        assert!(anyone_allowed_in(dir.path()));
        std::fs::write(dir.path().join(a), "0").unwrap();
        assert!(!anyone_allowed_in(dir.path()));
    }
}
