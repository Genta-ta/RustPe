//! JNI bridge untuk `com.fc.rustpe.bridge.NativeCore`.
//!
//! Seluruh method didaftarkan di `JNI_OnLoad` memakai `jni::native_method!`,
//! sehingga aman dipanggil dari thread Kotlin maupun thread Rust.

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, JNI_ERR, JNI_FALSE, JNI_TRUE, JNI_VERSION_1_6};
use jni::{jni_str, native_method, Env, JavaVM, NativeMethod};

use rustpe_common::{config, init_config, Config};

const BRIDGE_CLASS: &jni::strings::JNIStr = jni_str!("com/fc/rustpe/bridge/NativeCore");
pub const CORE_VERSION: &str = "0.1.0-M0";

static VM: OnceLock<JavaVM> = OnceLock::new();
static READY: Mutex<bool> = Mutex::new(false);

const METHODS: &[NativeMethod<'static>] = &[
    native_method! {
        static fn native_version() -> JString,
    },
    native_method! {
        static fn native_init(files_dir: JString) -> jboolean,
    },
    native_method! {
        static fn native_is_ready() -> jboolean,
    },
    native_method! {
        static fn native_status() -> JString,
    },
    native_method! {
        static fn native_shutdown(),
    },
];

fn native_version<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<JString<'local>> {
    JString::from_str(
        env,
        &format!("RustPE {} ({})", CORE_VERSION, rustpe_common::APP_PACKAGE),
    )
}

fn native_init<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    files_dir: JString<'local>,
) -> jni::errors::Result<jboolean> {
    let path = files_dir.try_to_string(env)?;
    if config().is_err() {
        let _ = init_config(Config::new(path));
    }
    match config() {
        Ok(cfg) => {
            let _ = std::fs::create_dir_all(cfg.scripts_dir());
            let _ = std::fs::create_dir_all(cfg.home_dir());
            // M0 smoke check antar-crate; M1–M3 akan menggantikan ini dengan
            // engine nyata (tree-sitter, PTY, transport LSP).
            let _ = rustpe_fs::list_dir(&cfg.files_dir);
            let _ = rustpe_editor::EditorEngine::open("");
            let _ = rustpe_terminal::PtySession::new(cfg);
            let _ = rustpe_lsp::request(1, "initialize", None);
            let mut ready = READY.lock().unwrap();
            *ready = true;
            Ok(JNI_TRUE)
        }
        Err(_) => Ok(JNI_FALSE),
    }
}

fn native_is_ready<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<jboolean> {
    Ok(if *READY.lock().unwrap() {
        JNI_TRUE
    } else {
        JNI_FALSE
    })
}

fn native_status<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<JString<'local>> {
    let status = serde_json::json!({
        "package": rustpe_common::APP_PACKAGE,
        "version": CORE_VERSION,
        "ready": *READY.lock().unwrap(),
        "filesDir": config().ok().map(|c| c.files_dir.display().to_string()),
        "autoUpdateScripts": config().ok().map(|c| c.auto_update_scripts),
    });
    JString::from_str(env, &status.to_string())
}

fn native_shutdown<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    let mut ready = READY.lock().unwrap();
    *ready = false;
    Ok(())
}

/// `JavaVM` diterima by-value sesuai konvensi JNI; representasi internalnya
/// adalah pointer transparan sehingga aman di ABI meski bukan `repr(C)`.
#[allow(improper_ctypes_definitions)]
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnLoad(vm: JavaVM, _reserved: *mut c_void) -> jint {
    let register = vm.attach_current_thread(|env| -> jni::errors::Result<jint> {
        let class = env.find_class(BRIDGE_CLASS)?;
        unsafe { env.register_native_methods(class, METHODS) }?;
        Ok(JNI_VERSION_1_6)
    });
    let version = match register {
        Ok(version) => version,
        Err(_) => return JNI_ERR,
    };
    let _ = VM.set(vm);
    version
}

/// Dipakai oleh modul lain untuk menjadwalkan callback ke UI Kotlin dari thread Rust.
pub fn java_vm() -> Option<&'static JavaVM> {
    VM.get()
}
