//! Installs and removes the service. Runs elevated.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use windows_service::service::{
    Service, ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl, ServiceFailureActions, ServiceFailureResetPeriod,
    ServiceInfo, ServiceStartType, ServiceState, ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
use windows_sys::Win32::System::Services::{
    ChangeServiceConfig2W, SERVICE_CONFIG_REQUIRED_PRIVILEGES_INFO, SERVICE_REQUIRED_PRIVILEGES_INFOW,
};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

use super::{consent_dir, data_dir, installed_exe, system32, wide, NAME, SERVICE};

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\BetterTroveToolsCapture";

pub fn install() -> Result<()> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
    let existing = manager.open_service(SERVICE, ServiceAccess::ALL_ACCESS).ok();
    if let Some(service) = &existing {
        stop(service)?;
    }

    // The app's own folder may be writable by anyone, so the service runs from a copy in Program Files.
    let exe = installed_exe()?;
    std::fs::create_dir_all(exe.parent().unwrap())?;
    let new = exe.with_extension("new");
    std::fs::copy(std::env::current_exe()?, &new).context("copying the service")?;
    retry(|| std::fs::rename(&new, &exe)).context("replacing the service")?;

    let info = ServiceInfo {
        name: SERVICE.into(),
        display_name: NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe.clone(),
        launch_arguments: vec![OsString::from("service")],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    };
    let service = match existing {
        Some(service) => {
            service.change_config(&info)?;
            service
        }
        None => manager.create_service(&info, ServiceAccess::ALL_ACCESS)?,
    };
    service.set_description("Records Trove's network traffic for Better Trove Tools and sends it after 48 hours.")?;
    service.update_failure_actions(ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(86400)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![ServiceAction { action_type: ServiceActionType::Restart, delay: Duration::from_secs(60) }; 3]),
    })?;
    drop_privileges(&service)?;
    firewall(Some(&exe))?;
    register(&exe)?;
    consent()?;
    service.start::<&str>(&[]).context("starting the service")?;
    Ok(())
}

/// The machine-wide folder where each user writes their opt-in. Made here,
/// elevated, with an ACL that lets any user add only their own file while the
/// SYSTEM service reads them all. SYSTEM seeing a user's own registry hive is
/// not reliable on every machine, so the opt-in travels through a file instead.
fn consent() -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let dir = consent_dir()?;
    std::fs::create_dir_all(&dir)?;
    let out = Command::new(system32()?.join("icacls.exe"))
        .arg(&dir)
        .arg("/inheritance:r")
        .args(["/grant:r", "*S-1-5-18:(OI)(CI)F"]) // SYSTEM
        .args(["/grant:r", "*S-1-5-32-544:(OI)(CI)F"]) // Administrators
        .args(["/grant:r", "*S-1-3-0:(OI)(CI)(IO)F"]) // each file's own creator
        .args(["/grant:r", "*S-1-5-11:(CI)(RX,WD,AD)"]) // signed-in users may add files, not read others'
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    anyhow::ensure!(out.status.success(), "setting opt-in folder permissions failed");
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    if let Ok(service) = manager.open_service(SERVICE, ServiceAccess::ALL_ACCESS) {
        stop(&service)?;
        service.delete()?;
    }
    firewall(None)?;
    let data = data_dir()?;
    retry(|| match std::fs::remove_dir_all(&data) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    })
    .context("deleting the captures")?;
    match std::fs::remove_dir_all(consent_dir()?) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e).context("deleting the opt-in folder"),
        _ => {}
    }
    match RegKey::predef(HKEY_LOCAL_MACHINE).delete_subkey_all(UNINSTALL_KEY) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }

    let exe = installed_exe()?;
    let dir = exe.parent().unwrap();
    if dir.exists() && std::fs::remove_dir_all(dir).is_err() {
        // This is the installed copy running. Renamed first, so that a new install before the reboot survives it.
        let old = dir.join(format!("{}.old", std::process::id()));
        std::fs::rename(&exe, &old)?;
        for path in [old.as_path(), dir] {
            unsafe { MoveFileExW(wide(path).as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
        }
    }
    Ok(())
}

fn stop(service: &Service) -> Result<()> {
    if service.query_status()?.current_state != ServiceState::Stopped {
        // Fails when it is already stopping; the wait below decides.
        let _ = service.stop();
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while service.query_status()?.current_state != ServiceState::Stopped {
        anyhow::ensure!(Instant::now() < deadline, "the service did not stop");
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// The exe stays locked for a moment after the service has stopped.
fn retry(mut f: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..20 {
        if f().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    f()
}

/// LocalSystem without the privileges the service has no use for.
fn drop_privileges(service: &Service) -> io::Result<()> {
    let mut list = wide("SeChangeNotifyPrivilege");
    list.push(0);
    let info = SERVICE_REQUIRED_PRIVILEGES_INFOW { pmszRequiredPrivileges: list.as_mut_ptr() };
    match unsafe { ChangeServiceConfig2W(service.raw_handle(), SERVICE_CONFIG_REQUIRED_PRIVILEGES_INFO, (&raw const info).cast()) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// Windows Firewall hides incoming packets from a program without a rule.
/// The service opens no port, so the rule lets nothing in.
fn firewall(exe: Option<&Path>) -> Result<()> {
    let netsh = |args: &[OsString]| -> io::Result<bool> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = Command::new(system32()?.join("netsh.exe")).args(["advfirewall", "firewall"]).args(args).creation_flags(CREATE_NO_WINDOW).output()?;
        Ok(out.status.success())
    };
    let named = |s: &str| OsString::from(format!("{s}={NAME}"));
    // Fails when there is no rule yet.
    netsh(&["delete".into(), "rule".into(), named("name")])?;
    if let Some(exe) = exe {
        let mut program = OsString::from("program=");
        program.push(exe);
        let args = ["add".into(), "rule".into(), named("name"), "dir=in".into(), "action=allow".into(), "protocol=TCP".into(), program];
        anyhow::ensure!(netsh(&args)?, "adding the firewall rule failed");
    }
    Ok(())
}

/// Lists the service under Installed apps, so it can be removed without the app.
fn register(exe: &Path) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(UNINSTALL_KEY)?;
    let path = exe.display().to_string();
    for (name, value) in [
        ("DisplayName", NAME),
        ("DisplayVersion", crate::VERSION),
        ("Publisher", "Aallyn Reed"),
        ("DisplayIcon", &path),
        ("UninstallString", &format!("\"{path}\" uninstall")),
    ] {
        key.set_value(name, &value)?;
    }
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)
}
