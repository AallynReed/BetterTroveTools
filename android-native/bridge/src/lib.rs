//! JNI bridge from `net.aallyn.btt.Core` to btt-core. Empty on other targets.
#![cfg(target_os = "android")]

use std::ffi::{c_char, c_int, CString};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use btt_core::{Dialog, Host};
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JObject, JString, JValue};
use jni::refs::Global;
use jni::{jni_sig, jni_str, EnvUnowned, JavaVM};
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

/// The Kotlin `Core` object. Core's own threads cannot look app classes up, so it is kept from `init`.
static CORE: OnceLock<Global<JObject<'static>>> = OnceLock::new();

struct AndroidHost;

impl AndroidHost {
    fn push(&self, name: &str, args: Vec<Value>, keep: Option<&str>) -> Result<(), Failed> {
        let core = CORE.get().ok_or_else(|| Failed("core is not running".into()))?;
        JavaVM::singleton()?.attach_current_thread(|env| {
            let name = env.new_string(name)?;
            let args = env.new_string(Value::Array(args).to_string())?;
            let keep = env.new_string(keep.unwrap_or_default())?;
            env.call_method(
                core,
                jni_str!("push"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
                &[JValue::Object(&name), JValue::Object(&args), JValue::Object(&keep)],
            )?;
            Ok(())
        })
    }

    fn unsupported(&self, what: &str) {
        log_warning(&format!("{what} is not implemented on Android"));
    }
}

impl Host for AndroidHost {
    fn call_js(&self, name: &str, args: Vec<Value>, keep: Option<&str>) {
        if let Err(e) = self.push(name, args, keep) {
            log_warning(&format!("push {name}: {e}"));
        }
    }
    fn page_ready(&self) -> bool {
        CORE.get().is_some()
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
pub extern "system" fn Java_net_aallyn_btt_Core_init<'l>(mut env: EnvUnowned<'l>, this: JObject<'l>, resource_dir: JString<'l>, data_dir: JString<'l>) {
    env.with_env(|env| -> Result<(), Failed> {
        let resource_dir = PathBuf::from(resource_dir.try_to_string(env)?);
        let data_dir = data_dir.try_to_string(env)?;
        let core = env.new_global_ref(&this)?;
        CORE.get_or_init(|| core);
        std::env::set_var(btt_core::paths::DATA_DIR_ENV_VAR, &data_dir);
        std::env::set_var("HOME", &data_dir);
        btt_core::init(Box::new(AndroidHost), resource_dir, false, None);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Runs one core command. `args` is a JSON array of positional arguments, as in `btt_core::call`.
#[no_mangle]
pub extern "system" fn Java_net_aallyn_btt_Core_call<'l>(mut env: EnvUnowned<'l>, _this: JObject<'l>, name: JString<'l>, args: JString<'l>) -> JString<'l> {
    env.with_env(|env| -> Result<JString<'l>, Failed> {
        let name = name.try_to_string(env)?;
        let args: Vec<Value> = serde_json::from_str(&args.try_to_string(env)?).map_err(|e| Failed(format!("{name}: arguments are not a JSON array: {e}")))?;
        let result = btt_core::call(&name, args).ok_or_else(|| Failed(format!("No backend function named '{name}'")))?.map_err(Failed)?;
        Ok(env.new_string(result.to_string())?)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Keeps core's live feed open while the app is on screen.
#[no_mangle]
pub extern "system" fn Java_net_aallyn_btt_Core_live<'l>(_env: EnvUnowned<'l>, _this: JObject<'l>, on: jni::sys::jboolean) {
    btt_core::home::set_live_feed_active(on);
}

/// GETs `url` through core's web client, listed in the request log under `label`.
#[no_mangle]
pub extern "system" fn Java_net_aallyn_btt_Core_download<'l>(mut env: EnvUnowned<'l>, _this: JObject<'l>, label: JString<'l>, url: JString<'l>) -> JByteArray<'l> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    env.with_env(|env| -> Result<JByteArray<'l>, Failed> {
        let (label, url) = (label.try_to_string(env)?, url.try_to_string(env)?);
        let request = btt_core::ctx().external_request(&label, &url);
        let got = btt_core::http::send(btt_core::http::get(&url).timeout(Duration::from_secs(20)))
            .and_then(btt_core::http::raise_for_status)
            .and_then(|reply| btt_core::http::read_bytes(reply, LIMIT + 1));
        let got = match got {
            Ok(bytes) if bytes.len() as u64 > LIMIT => Err(Failed(format!("{url} is over {LIMIT} bytes"))),
            Ok(bytes) => Ok(bytes),
            Err(e) => Err(Failed(e.to_string())),
        };
        request.finish(got.is_ok());
        Ok(env.byte_array_from_slice(&got?)?)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
