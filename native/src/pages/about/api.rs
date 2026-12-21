//! About's endpoints.

use iced::Task;

use crate::core::{envelope, s, typed};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SystemInfo {
    pub os: String,
    pub os_release: String,
    pub architecture: String,
    pub processor: String,
}

pub fn system_info() -> Task<Result<SystemInfo, String>> {
    typed("get_system_info", vec![], |v| {
        let d = envelope(v)?;
        Ok(SystemInfo { os: s(&d, "os"), os_release: s(&d, "os_release"), architecture: s(&d, "architecture"), processor: s(&d, "processor") })
    })
}

pub fn app_license() -> Task<Result<String, String>> {
    typed("get_app_license", vec![], |v| envelope(v).map(|d| s(&d, "text")))
}
