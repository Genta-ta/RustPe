//! JNI bridge untuk `com.fc.rustpe.bridge.NativeCore`.
//!
//! Seluruh method didaftarkan di `JNI_OnLoad` memakai `jni::native_method!`,
//! sehingga aman dipanggil dari thread Kotlin maupun thread Rust.
//! `NativeCore` adalah `object` Kotlin, jadi semua native method adalah
//! instance method (menerima `JObject` `this` = `NativeCore.INSTANCE`).
//! Method M1 mengembalikan envelope JSON `{"ok":true,"data":...}` atau
//! `{"ok":false,"error":"..."}` agar error Rust tidak menabrak UI Kotlin.

use std::ffi::c_void;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use jni::objects::{JObject, JString};
use jni::sys::{jboolean, jint, JNI_ERR, JNI_FALSE, JNI_TRUE, JNI_VERSION_1_6};
use jni::{jni_str, native_method, Env, JavaVM, NativeMethod};
use serde_json::json;

use rustpe_common::{config, init_config, Config, CoreError, Result};

const BRIDGE_CLASS: &jni::strings::JNIStr = jni_str!("com/fc/rustpe/bridge/NativeCore");
pub const CORE_VERSION: &str = "0.1.0-M2";
const MAX_EDITOR_FILE_BYTES: u64 = 4 * 1024 * 1024;

static VM: OnceLock<JavaVM> = OnceLock::new();
static READY: Mutex<bool> = Mutex::new(false);

const METHODS: &[NativeMethod<'static>] = &[
    native_method! {
        fn native_version() -> JString,
    },
    native_method! {
        fn native_init(files_dir: JString) -> jboolean,
    },
    native_method! {
        fn native_is_ready() -> jboolean,
    },
    native_method! {
        fn native_status() -> JString,
    },
    native_method! {
        fn native_shutdown(),
    },
    native_method! {
        fn native_list_dir(path: JString) -> JString,
    },
    native_method! {
        fn native_read_text(path: JString) -> JString,
    },
    native_method! {
        fn native_write_text(path: JString, content: JString) -> JString,
    },
    native_method! {
        fn native_mkdir(path: JString) -> JString,
    },
    native_method! {
        fn native_highlight(path: JString, text: JString) -> JString,
    },
    native_method! {
        fn native_language_name(path: JString) -> JString,
    },
    native_method! {
        fn native_pty_spawn(cwd: JString, cols: jint, rows: jint) -> JString,
    },
    native_method! {
        fn native_pty_write(id: jint, data: JString) -> JString,
    },
    native_method! {
        fn native_pty_read(id: jint) -> JString,
    },
    native_method! {
        fn native_pty_resize(id: jint, cols: jint, rows: jint) -> JString,
    },
    native_method! {
        fn native_pty_close(id: jint) -> JString,
    },
    native_method! {
        fn native_pty_status(id: jint) -> JString,
    },
    native_method! {
        fn native_pty_list() -> JString,
    },
    native_method! {
        fn native_mirror_start() -> JString,
    },
    native_method! {
        fn native_mirror_stop() -> JString,
    },
    native_method! {
        fn native_mirror_status() -> JString,
    },
    native_method! {
        fn native_mirror_script() -> JString,
    },
    native_method! {
        fn native_mirror_read() -> JString,
    },
    native_method! {
        fn native_mirror_write(data: JString) -> JString,
    },
    native_method! {
        fn native_mirror_resize(cols: jint, rows: jint) -> JString,
    },
];

fn ok_json(data: serde_json::Value) -> String {
    json!({ "ok": true, "data": data }).to_string()
}

fn err_json(err: &impl std::fmt::Display) -> String {
    json!({ "ok": false, "error": err.to_string() }).to_string()
}

fn envelope<T: serde::Serialize>(res: Result<T>) -> String {
    match res {
        Ok(v) => match serde_json::to_value(v) {
            Ok(value) => ok_json(value),
            Err(e) => err_json(&e),
        },
        Err(e) => err_json(&e),
    }
}

fn native_version<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
) -> jni::errors::Result<JString<'local>> {
    JString::from_str(
        env,
        &format!("RustPE {} ({})", CORE_VERSION, rustpe_common::APP_PACKAGE),
    )
}

fn native_init<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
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
            let _ = std::fs::create_dir_all(cfg.tmp_dir());
            let _ = std::fs::create_dir_all(cfg.usr_dir().join("bin"));
            let _ = rustpe_fs::list_dir(&cfg.files_dir);
            let _ = rustpe_editor::EditorEngine::open(None, "");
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
    _this: JObject<'local>,
) -> jni::errors::Result<jboolean> {
    Ok(if *READY.lock().unwrap() {
        JNI_TRUE
    } else {
        JNI_FALSE
    })
}

fn native_status<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
) -> jni::errors::Result<JString<'local>> {
    let status = json!({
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
    _this: JObject<'local>,
) -> jni::errors::Result<()> {
    let mut ready = READY.lock().unwrap();
    *ready = false;
    Ok(())
}

fn native_list_dir<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
) -> jni::errors::Result<JString<'local>> {
    let path = path.try_to_string(env)?;
    let result = rustpe_fs::list_dir(Path::new(&path));
    JString::from_str(env, &envelope(result))
}

fn native_read_text<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
) -> jni::errors::Result<JString<'local>> {
    let path = path.try_to_string(env)?;
    let result = (|| -> Result<String> {
        let p = Path::new(&path);
        let meta = std::fs::metadata(p)?;
        if meta.len() > MAX_EDITOR_FILE_BYTES {
            return Err(CoreError::InvalidPath("file terlalu besar untuk editor (maks 4 MB)".into()));
        }
        rustpe_fs::read_text(p)
    })();
    JString::from_str(env, &envelope(result))
}

fn native_write_text<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
    content: JString<'local>,
) -> jni::errors::Result<JString<'local>> {
    let path = path.try_to_string(env)?;
    let content = content.try_to_string(env)?;
    let result = rustpe_fs::write_text(Path::new(&path), &content);
    JString::from_str(env, &envelope(result.map(|()| json!({ "written": content.len() }))))
}

fn native_mkdir<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
) -> jni::errors::Result<JString<'local>> {
    let path = path.try_to_string(env)?;
    let result = std::fs::create_dir_all(Path::new(&path))
        .map(|()| json!({ "created": path }))
        .map_err(CoreError::from);
    JString::from_str(env, &envelope(result))
}

fn native_highlight<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
    text: JString<'local>,
) -> jni::errors::Result<JString<'local>> {
    let path = path.try_to_string(env)?;
    let text = text.try_to_string(env)?;
    let engine = rustpe_editor::EditorEngine::open(Some(Path::new(&path)), text);
    let result = engine.highlight_json().and_then(|s| {
        serde_json::from_str::<serde_json::Value>(&s).map_err(CoreError::from)
    });
    JString::from_str(env, &envelope(result))
}

fn native_language_name<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
) -> jni::errors::Result<JString<'local>> {
    let path = path.try_to_string(env)?;
    let name = rustpe_editor::Language::from_path(Path::new(&path))
        .map(|l| l.id())
        .unwrap_or("");
    JString::from_str(env, name)
}

fn dim(v: jint) -> u16 {
    u16::try_from(v).unwrap_or(0)
}

fn native_pty_spawn<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    cwd: JString<'local>,
    cols: jint,
    rows: jint,
) -> jni::errors::Result<JString<'local>> {
    let cwd = cwd.try_to_string(env)?;
    let result = (|| -> Result<rustpe_terminal::SessionInfo> {
        let cfg = config()?;
        let spec =
            rustpe_terminal::default_spec(cfg, Some(Path::new(&cwd)), dim(cols), dim(rows));
        rustpe_terminal::spawn_session(&spec)
    })();
    JString::from_str(env, &envelope(result))
}

fn native_pty_write<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    id: jint,
    data: JString<'local>,
) -> jni::errors::Result<JString<'local>> {
    let data = data.try_to_string(env)?;
    let result = rustpe_terminal::write_input(id as u32, &data)
        .map(|written| json!({ "written": written }));
    JString::from_str(env, &envelope(result))
}

fn native_pty_read<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    id: jint,
) -> jni::errors::Result<JString<'local>> {
    let result = rustpe_terminal::take_output(id as u32)
        .map(|output| json!({ "output": output }));
    JString::from_str(env, &envelope(result))
}

fn native_pty_resize<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    id: jint,
    cols: jint,
    rows: jint,
) -> jni::errors::Result<JString<'local>> {
    let result = rustpe_terminal::resize(id as u32, dim(cols), dim(rows));
    JString::from_str(env, &envelope(result))
}

fn native_pty_close<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    id: jint,
) -> jni::errors::Result<JString<'local>> {
    let result = rustpe_terminal::close_session(id as u32);
    JString::from_str(env, &envelope(result))
}

fn native_pty_status<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    id: jint,
) -> jni::errors::Result<JString<'local>> {
    let result = rustpe_terminal::session_info(id as u32);
    JString::from_str(env, &envelope(result))
}

fn native_pty_list<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
) -> jni::errors::Result<JString<'local>> {
    let result: Result<Vec<rustpe_terminal::SessionInfo>> = Ok(rustpe_terminal::list_sessions());
    JString::from_str(env, &envelope(result))
}

fn native_mirror_start<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
) -> jni::errors::Result<JString<'local>> {
    let result = rustpe_terminal::mirror::start();
    JString::from_str(env, &envelope(result))
}

fn native_mirror_stop<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
) -> jni::errors::Result<JString<'local>> {
    rustpe_terminal::mirror::stop();
    JString::from_str(env, &ok_json(json!({ "stopped": true })))
}

fn native_mirror_status<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
) -> jni::errors::Result<JString<'local>> {
    let result = rustpe_terminal::mirror::status();
    JString::from_str(env, &envelope(result))
}

fn native_mirror_script<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
) -> jni::errors::Result<JString<'local>> {
    JString::from_str(
        env,
        &ok_json(json!({ "script": rustpe_terminal::mirror::script() })),
    )
}

fn native_mirror_read<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
) -> jni::errors::Result<JString<'local>> {
    let result = rustpe_terminal::mirror::take_output()
        .map(|output| json!({ "output": output }));
    JString::from_str(env, &envelope(result))
}

fn native_mirror_write<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    data: JString<'local>,
) -> jni::errors::Result<JString<'local>> {
    let data = data.try_to_string(env)?;
    let result = rustpe_terminal::mirror::write(&data)
        .map(|written| json!({ "written": written }));
    JString::from_str(env, &envelope(result))
}

fn native_mirror_resize<'local>(
    env: &mut Env<'local>,
    _this: JObject<'local>,
    cols: jint,
    rows: jint,
) -> jni::errors::Result<JString<'local>> {
    let result = rustpe_terminal::mirror::resize(dim(cols), dim(rows))
        .map(|()| json!({ "resized": true }));
    JString::from_str(env, &envelope(result))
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
