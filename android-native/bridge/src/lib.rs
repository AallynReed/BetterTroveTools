//! JNI bridge from `net.aallyn.btt.proof.Core` to btt-core. Empty on other targets.
#![cfg(target_os = "android")]

use std::ffi::{c_char, c_int, CString};
use std::path::PathBuf;

use btt_core::{Dialog, Host};
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JObject, JString};
use jni::EnvUnowned;
use serde_json::Value;

#[link(name = "log")]
extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

fn log_warning(text: &str) {
    const WARN: c_int = 5;
    let text = CString::new(text.replace('\0', " ")).expect("no NUL left");
    unsafe { __android_log_write(WARN, c"btt-core".as_ptr(), text.as_ptr()) };
}

#[derive(Debug)]
struct Failed(String);

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Failed {}

impl From<jni::errors::Error> for Failed {
    fn from(e: jni::errors::Error) -> Self {
        Failed(format!("JNI: {e}"))
    }
}

struct AndroidHost;

impl AndroidHost {
    fn unsupported(&self, what: &str) {
        log_warning(&format!("{what} is not implemented on Android"));
    }
}

impl Host for AndroidHost {
    fn call_js(&self, name: &str, _args: Vec<Value>, _keep: Option<&str>) {
        self.unsupported(&format!("push {name}"));
    }
    fn page_ready(&self) -> bool {
        false
    }
    fn pick_folder(&self, _: Dialog) -> Option<PathBuf> {
        self.unsupported("pick_folder");
        None
    }
    fn pick_file(&self, _: Dialog) -> Option<PathBuf> {
        self.unsupported("pick_file");
        None
    }
    fn pick_files(&self, _: Dialog) -> Vec<PathBuf> {
        self.unsupported("pick_files");
        Vec::new()
    }
    fn save_file(&self, _: Dialog) -> Option<PathBuf> {
        self.unsupported("save_file");
        None
    }
    fn notify(&self, _: &str, _: &str) -> bool {
        self.unsupported("notify");
        false
    }
    fn notifications_available(&self) -> bool {
        false
    }
    fn set_reminders_active(&self, _: bool) {
        self.unsupported("set_reminders_active");
    }
    fn exit_after(&self, _: f64) {
        self.unsupported("exit_after");
    }
}

/// `resource_dir` holds `web/assets/data`; `data_dir` is where core keeps its own files.
#[no_mangle]
pub extern "system" fn Java_net_aallyn_btt_proof_Core_init<'l>(mut env: EnvUnowned<'l>, _this: JObject<'l>, resource_dir: JString<'l>, data_dir: JString<'l>) {
    env.with_env(|env| -> Result<(), Failed> {
        let resource_dir = PathBuf::from(resource_dir.try_to_string(env)?);
        let data_dir = data_dir.try_to_string(env)?;
        std::env::set_var(btt_core::paths::DATA_DIR_ENV_VAR, &data_dir);
        std::env::set_var("HOME", &data_dir);
        btt_core::init(Box::new(AndroidHost), resource_dir, false, None);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Runs one core command. `args` is a JSON array of positional arguments, as in `btt_core::call`.
#[no_mangle]
pub extern "system" fn Java_net_aallyn_btt_proof_Core_call<'l>(mut env: EnvUnowned<'l>, _this: JObject<'l>, name: JString<'l>, args: JString<'l>) -> JString<'l> {
    env.with_env(|env| -> Result<JString<'l>, Failed> {
        let name = name.try_to_string(env)?;
        let args: Vec<Value> = serde_json::from_str(&args.try_to_string(env)?).map_err(|e| Failed(format!("{name}: arguments are not a JSON array: {e}")))?;
        let result = btt_core::call(&name, args).ok_or_else(|| Failed(format!("No backend function named '{name}'")))?.map_err(Failed)?;
        Ok(env.new_string(result.to_string())?)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
