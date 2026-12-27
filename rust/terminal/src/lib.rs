//! PTY + proot/rootfs session manager untuk RustPE (M2).
//!
//! Setiap session memakai pseudo-terminal bionic (`openpty`) dan child process
//! yang di-`execve`. Jika rootfs + `proot` tersedia di `filesDir`, shell dijalankan
//! di dalam rootfs memakai `proot` (tanpa root, mengikuti pola AndroidPE);
//! jika belum ada rootfs, fallback ke `/system/bin/sh -i` agar terminal tetap
//! bisa dipakai dan diuji langsung di perangkat.

use libc::{
    c_char, c_int, kill, pid_t, poll, pollfd, termios, winsize, EAGAIN, EINTR, EIO, POLLIN,
    SIGWINCH, SIGTERM, TIOCSCTTY, TIOCSWINSZ, WEXITSTATUS, WIFEXITED, WIFSIGNALED, WNOHANG,
    WTERMSIG,
};
use rustpe_common::{Config, CoreError, Result};
use serde::Serialize;
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::ffi::CString;
use std::fs;
use std::io::{self, Read};
use std::os::fd::RawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};

unsafe extern "C" {
    /// Tersedia di bionic libc (`/system/lib64/libc.so`); tidak dideklarasikan
    /// oleh crate `libc` untuk target android.
    fn openpty(
        amaster: *mut c_int,
        aslave: *mut c_int,
        name: *mut c_char,
        termp: *const termios,
        winp: *const winsize,
    ) -> c_int;
}

const MAX_OUTPUT_BUFFER: usize = 512 * 1024;
const DEFAULT_COLS: u16 = 80;
const DEFAULT_ROWS: u16 = 24;
const POLL_TIMEOUT_MS: c_int = 100;

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub id: u32,
    pub pid: i32,
    pub shell: String,
    pub cwd: String,
    pub cols: u16,
    pub rows: u16,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub rootfs: bool,
    pub bytes_read: u64,
}

#[derive(Debug, Clone)]
pub struct SpawnSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    pub cols: u16,
    pub rows: u16,
    pub rootfs: bool,
}

/// Tentukan bagaimana shell dijalankan: `proot` + rootfs jika sudah terpasang,
/// jika tidak langsung `/system/bin/sh -i` di dalam `filesDir/home`.
pub fn default_spec(cfg: &Config, cwd: Option<&Path>, cols: u16, rows: u16) -> SpawnSpec {
    let cols = clamp_dim(cols, DEFAULT_COLS);
    let rows = clamp_dim(rows, DEFAULT_ROWS);
    let home = cfg.home_dir();
    let workdir = cwd
        .filter(|p| p.is_dir())
        .unwrap_or(&home)
        .to_path_buf();

    let mut env = base_env(cfg, cols, rows);
    let proot = cfg.proot_bin();
    let has_rootfs = rootfs_installed(cfg);

    if has_rootfs && proot.is_file() {
        let rootfs = cfg.rootfs_dir();
        let tmp = cfg.tmp_dir();
        let _ = fs::create_dir_all(tmp.join("proot"));
        let _ = fs::create_dir_all(rootfs.join(".l2s"));
        env.push(("PROOT_TMP_DIR".into(), tmp.join("proot").display().to_string()));
        env.push((
            "LD_LIBRARY_PATH".into(),
            cfg.proot_lib_dir().display().to_string(),
        ));
        env.push((
            "PROOT_L2S_DIR".into(),
            rootfs.join(".l2s").display().to_string(),
        ));
        env.push(("ROOTFS".into(), rootfs.display().to_string()));

        let inner_cwd = if workdir.starts_with(&cfg.files_dir) {
            workdir.clone()
        } else {
            PathBuf::from("/root")
        };
        let mut args = vec![
            format!("--rootfs={}", rootfs.display()),
            format!("--cwd={}", inner_cwd.display()),
            "--change-id=0:0".into(),
            "--link2symlink".into(),
            "--sysvipc".into(),
            "--kill-on-exit".into(),
            "-L".into(),
            "--bind=/dev".into(),
            "--bind=/dev/urandom:/dev/random".into(),
            "--bind=/proc".into(),
            "--bind=/sys".into(),
            format!("--bind={}:/dev/shm", tmp.display()),
            format!("--bind={}", cfg.files_dir.display()),
        ];
        if Path::new("/storage/emulated/0").is_dir() {
            args.push("--bind=/storage/emulated/0:/sdcard".into());
            args.push("--bind=/storage/emulated/0".into());
        }
        for mnt in ["/apex", "/system", "/vendor", "/product"] {
            if Path::new(mnt).is_dir() {
                args.push(format!("--bind={mnt}"));
            }
        }
        // `/usr/bin/env -i` membersihkan LD_LIBRARY_PATH / PROOT_TMP_DIR milik
        // proot sebelum menjalankan bash di rootfs (pola AndroidPE).
        args.push("/usr/bin/env".into());
        args.push("-i".into());
        for (k, v) in &env {
            if matches!(
                k.as_str(),
                "PROOT_TMP_DIR" | "LD_LIBRARY_PATH" | "PROOT_L2S_DIR"
            ) {
                continue;
            }
            args.push(format!("{k}={v}"));
        }
        args.push("/bin/bash".into());
        args.push("--login".into());
        args.push("-i".into());

        SpawnSpec {
            program: proot.display().to_string(),
            args,
            env,
            // `proot` harus dijalankan dari host filesystem, bukan dari rootfs.
            cwd: cfg.files_dir.clone(),
            cols,
            rows,
            rootfs: true,
        }
    } else {
        SpawnSpec {
            program: "/system/bin/sh".into(),
            args: vec!["-i".into()],
            env,
            cwd: workdir,
            cols,
            rows,
            rootfs: false,
        }
    }
}

fn clamp_dim(v: u16, default: u16) -> u16 {
    if (1..=500).contains(&v) { v } else { default }
}

fn base_env(cfg: &Config, cols: u16, rows: u16) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| {
            k.starts_with("ANDROID_")
                || k == "EXTERNAL_STORAGE"
                || k == "BOOTCLASSPATH"
                || k == "DEX2OATBOOTCLASSPATH"
        })
        .collect();
    let path = if rootfs_installed(cfg) {
        format!(
            "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/system/bin:/system/xbin:{}",
            cfg.scripts_dir().display()
        )
    } else {
        format!(
            "/system/bin:/system/xbin:{}",
            cfg.scripts_dir().display()
        )
    };
    for (k, v) in [
        ("HOME", cfg.home_dir().display().to_string()),
        ("FILES", cfg.files_dir.display().to_string()),
        ("PREFIX", cfg.files_dir.join("usr").display().to_string()),
        ("TMPDIR", cfg.tmp_dir().display().to_string()),
        ("TMP", cfg.tmp_dir().display().to_string()),
        ("TERM", "xterm-256color".into()),
        ("COLORTERM", "truecolor".into()),
        ("LANG", "C.UTF-8".into()),
        ("LC_ALL", "C.UTF-8".into()),
        ("COLUMNS", cols.to_string()),
        ("LINES", rows.to_string()),
        ("PATH", path),
    ] {
        env.retain(|(key, _)| key != k);
        env.push((k.into(), v));
    }
    env
}

struct Inner {
    id: u32,
    pid: pid_t,
    master_fd: RawFd,
    shell: String,
    cwd: String,
    cols: u16,
    rows: u16,
    rootfs: bool,
    output: Arc<Mutex<Vec<u8>>>,
    running: Arc<AtomicBool>,
    exit_code: Arc<AtomicI32>,
    bytes_read: Arc<AtomicU64>,
    reader: Option<JoinHandle<()>>,
}

impl Inner {
    fn info(&self) -> SessionInfo {
        let code = self.exit_code.load(Ordering::Relaxed);
        SessionInfo {
            id: self.id,
            pid: self.pid,
            shell: self.shell.clone(),
            cwd: self.cwd.clone(),
            cols: self.cols,
            rows: self.rows,
            running: self.running.load(Ordering::Relaxed),
            exit_code: if code == i32::MIN { None } else { Some(code) },
            rootfs: self.rootfs,
            bytes_read: self.bytes_read.load(Ordering::Relaxed),
        }
    }
}

static SESSIONS: OnceLock<Mutex<HashMap<u32, Inner>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn sessions() -> &'static Mutex<HashMap<u32, Inner>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn to_cstring(s: &str) -> Result<CString> {
    CString::new(s).map_err(|e| CoreError::InvalidPath(format!("NUL di string: {e}")))
}

fn build_c_args(spec: &SpawnSpec) -> Result<(Vec<CString>, Vec<*const c_char>, Vec<CString>, Vec<*const c_char>)> {
    let prog = to_cstring(&spec.program)?;
    let mut argv: Vec<CString> = vec![prog.clone()];
    for a in &spec.args {
        argv.push(to_cstring(a)?);
    }
    let mut envp: Vec<CString> = Vec::with_capacity(spec.env.len());
    for (k, v) in &spec.env {
        envp.push(to_cstring(&format!("{k}={v}"))?);
    }
    let mut argv_ptrs: Vec<*const c_char> = argv.iter().map(|s| s.as_ptr()).collect();
    argv_ptrs.push(std::ptr::null());
    let mut envp_ptrs: Vec<*const c_char> = envp.iter().map(|s| s.as_ptr()).collect();
    envp_ptrs.push(std::ptr::null());
    Ok((argv, argv_ptrs, envp, envp_ptrs))
}

/// Jalankan session PTY baru. Argumen C disiapkan *sebelum* `fork` agar child
/// hanya memakai syscall async-signal-safe (`setsid`, `ioctl`, `dup2`, `execve`).
pub fn spawn_session(spec: &SpawnSpec) -> Result<SessionInfo> {
    let (_argv, argv_ptrs, _envp, envp_ptrs) = build_c_args(spec)?;
    let program = to_cstring(&spec.program)?;
    let cwd = to_cstring(&spec.cwd.display().to_string())?;

    let mut master: c_int = -1;
    let mut slave: c_int = -1;
    let ws = winsize {
        ws_row: spec.rows,
        ws_col: spec.cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe { openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null(), &ws) };
    if rc != 0 {
        return Err(CoreError::Io(io::Error::last_os_error()));
    }

    let pid = unsafe { libc::fork() };
    if pid < 0 {
        let err = io::Error::last_os_error();
        unsafe {
            libc::close(master);
            libc::close(slave);
        }
        return Err(CoreError::Io(err));
    }

    if pid == 0 {
        // Child: hanya syscall async-signal-safe, tanpa alokasi Rust.
        unsafe {
            libc::setsid();
            libc::ioctl(slave, TIOCSCTTY, 0);
            libc::dup2(slave, 0);
            libc::dup2(slave, 1);
            libc::dup2(slave, 2);
            if master > 2 {
                libc::close(master);
            }
            if slave > 2 {
                libc::close(slave);
            }
            libc::chdir(cwd.as_ptr());
            libc::execve(program.as_ptr(), argv_ptrs.as_ptr(), envp_ptrs.as_ptr());
            libc::_exit(127);
        }
    }

    unsafe { libc::close(slave) };

    let output: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
    let running = Arc::new(AtomicBool::new(true));
    let exit_code = Arc::new(AtomicI32::new(i32::MIN));
    let bytes_read = Arc::new(AtomicU64::new(0));
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed) as u32;

    let ro = output.clone();
    let rr = running.clone();
    let re = exit_code.clone();
    let rb = bytes_read.clone();
    let reader = thread::Builder::new()
        .name(format!("rustpe-pty-{id}"))
        .spawn(move || {
            read_loop(master, pid, ro, rr.clone(), re, rb);
            rr.store(false, Ordering::Release);
        })
        .map_err(|e| CoreError::Io(io::Error::other(e)))?;

    let inner = Inner {
        id,
        pid,
        master_fd: master,
        shell: spec.program.clone(),
        cwd: spec.cwd.display().to_string(),
        cols: spec.cols,
        rows: spec.rows,
        rootfs: spec.rootfs,
        output,
        running,
        exit_code,
        bytes_read,
        reader: Some(reader),
    };
    let info = inner.info();
    sessions().lock().unwrap().insert(id, inner);
    Ok(info)
}

fn read_loop(
    fd: RawFd,
    pid: pid_t,
    output: Arc<Mutex<Vec<u8>>>,
    running: Arc<AtomicBool>,
    exit_code: Arc<AtomicI32>,
    bytes_read: Arc<AtomicU64>,
) {
    let mut buf = [0u8; 4096];
    loop {
        if !running.load(Ordering::Acquire) {
            break;
        }
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            let mut out = output.lock().unwrap();
            if out.len() >= MAX_OUTPUT_BUFFER {
                let drop = (out.len() + n as usize - MAX_OUTPUT_BUFFER).min(out.len());
                out.drain(..drop);
            }
            out.extend_from_slice(&buf[..n as usize]);
            bytes_read.fetch_add(n as u64, Ordering::Relaxed);
            continue;
        }
        if n == 0 {
            break;
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::Interrupted {
            continue;
        }
        if err.raw_os_error() == Some(EIO) || err.raw_os_error() == Some(EAGAIN) {
            // EIO: slave ditutup saat child keluar. EAGAIN: belum ada data.
        } else {
            break;
        }
        let mut pfd = pollfd {
            fd,
            events: POLLIN,
            revents: 0,
        };
        let pr = unsafe { poll(&mut pfd, 1, POLL_TIMEOUT_MS) };
        if pr < 0 && io::Error::last_os_error().raw_os_error() != Some(EINTR) {
            break;
        }
    }

    let mut status: c_int = 0;
    let w = unsafe { libc::waitpid(pid, &mut status, WNOHANG) };
    let code = if w == pid {
        if WIFEXITED(status) {
            WEXITSTATUS(status)
        } else if WIFSIGNALED(status) {
            -WTERMSIG(status)
        } else {
            -1
        }
    } else if running.load(Ordering::Acquire) {
        // Child masih hidup meski master ditutup; hentikan agar tidak orphan.
        unsafe { kill(pid, SIGTERM) };
        -1
    } else {
        -1
    };
    exit_code.store(code, Ordering::Release);
}

/// Ambil seluruh output yang terkumpul sejak pembacaan terakhir.
pub fn take_output(id: u32) -> Result<String> {
    let map = sessions().lock().unwrap();
    let s = map.get(&id).ok_or_else(|| session_not_found(id))?;
    let bytes: Vec<u8> = std::mem::take(&mut *s.output.lock().unwrap());
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Kirim input (UTF-8) ke master PTY.
pub fn write_input(id: u32, data: &str) -> Result<usize> {
    let map = sessions().lock().unwrap();
    let s = map.get(&id).ok_or_else(|| session_not_found(id))?;
    if !s.running.load(Ordering::Acquire) {
        return Err(CoreError::InvalidPath("session sudah berhenti".into()));
    }
    let bytes = data.as_bytes();
    let mut written = 0usize;
    while written < bytes.len() {
        let n = unsafe {
            libc::write(
                s.master_fd,
                bytes[written..].as_ptr().cast(),
                bytes.len() - written,
            )
        };
        if n > 0 {
            written += n as usize;
            continue;
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::Interrupted {
            continue;
        }
        return Err(CoreError::Io(err));
    }
    Ok(written)
}

pub fn resize(id: u32, cols: u16, rows: u16) -> Result<SessionInfo> {
    let map = sessions().lock().unwrap();
    let s = map.get(&id).ok_or_else(|| session_not_found(id))?;
    let cols = clamp_dim(cols, s.cols);
    let rows = clamp_dim(rows, s.rows);
    let ws = winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    if unsafe { libc::ioctl(s.master_fd, TIOCSWINSZ, &ws) } != 0 {
        return Err(CoreError::Io(io::Error::last_os_error()));
    }
    unsafe { kill(s.pid, SIGWINCH) };
    let mut info = s.info();
    info.cols = cols;
    info.rows = rows;
    Ok(info)
}

pub fn session_info(id: u32) -> Result<SessionInfo> {
    sessions()
        .lock()
        .unwrap()
        .get(&id)
        .map(|s| s.info())
        .ok_or_else(|| session_not_found(id))
}

pub fn list_sessions() -> Vec<SessionInfo> {
    let map = sessions().lock().unwrap();
    let mut list: Vec<SessionInfo> = map.values().map(|s| s.info()).collect();
    list.sort_by_key(|s| s.id);
    list
}

pub fn close_session(id: u32) -> Result<SessionInfo> {
    let mut map = sessions().lock().unwrap();
    let mut s = map.remove(&id).ok_or_else(|| session_not_found(id))?;
    let info = s.info();
    s.running.store(false, Ordering::Release);
    if s.pid > 0 {
        unsafe {
            kill(s.pid, SIGTERM);
        }
    }
    let reader = s.reader.take();
    drop(map);
    if let Some(handle) = reader {
        let _ = handle.join();
    }
    unsafe { libc::close(s.master_fd) };
    Ok(info)
}

pub fn close_all() {
    let ids: Vec<u32> = sessions().lock().unwrap().keys().copied().collect();
    for id in ids {
        let _ = close_session(id);
    }
}

fn session_not_found(id: u32) -> CoreError {
    CoreError::InvalidPath(format!("session PTY {id} tidak ditemukan"))
}

/// Ringkasan rootfs/proot untuk ditampilkan di UI.
pub fn rootfs_status(cfg: &Config) -> serde_json::Value {
    let rootfs = cfg.rootfs_dir();
    let proot = cfg.proot_bin();
    serde_json::json!({
        "rootfs": rootfs.display().to_string(),
        "rootfs_ready": rootfs_installed(cfg),
        "proot": proot.display().to_string(),
        "proot_ready": proot.is_file(),
        "use_proot": rootfs_installed(cfg) && proot.is_file(),
        "fallback_shell": "/system/bin/sh",
    })
}

/// Rootfs Ubuntu arm64 yang dipakai AndroidPE, dipin (URL + SHA-256 + ukuran)
/// agar instalasi otomatis tidak pernah mengunduh artefak yang tidak terverifikasi.
pub const UBUNTU_ROOTFS_URL: &str = "https://github.com/jkasdbt/AndroidPE-Packages/releases/download/rootfs/ubuntu-arm64.tar.gz";
pub const UBUNTU_ROOTFS_SHA256: &str =
    "7b2dced6dd56ad5e4a813fa25c8de307b655fdabc6ea9213175a92c48dabb048";
pub const UBUNTU_ROOTFS_BYTES: u64 = 29_865_086;

pub fn install_info(cfg: &Config) -> serde_json::Value {
    serde_json::json!({
        "url": UBUNTU_ROOTFS_URL,
        "sha256": UBUNTU_ROOTFS_SHA256,
        "size": UBUNTU_ROOTFS_BYTES,
        "archive": cfg.tmp_dir().join("download").join("ubuntu-arm64.tar.gz").display().to_string(),
        "rootfs": cfg.rootfs_dir().display().to_string(),
        "installed": rootfs_installed(cfg),
    })
}

pub fn rootfs_installed(cfg: &Config) -> bool {
    cfg.rootfs_dir().join("etc/passwd").is_file()
        && cfg.rootfs_dir().join("usr/bin/bash").is_file()
}

/// Verifikasi ukuran dan SHA-256 arsip sebelum ekstraksi.
pub fn verify_archive(path: &Path) -> Result<()> {
    let meta = fs::metadata(path)?;
    if meta.len() != UBUNTU_ROOTFS_BYTES {
        return Err(CoreError::InvalidPath(format!(
            "ukuran rootfs tidak cocok: {} (expected {UBUNTU_ROOTFS_BYTES})",
            meta.len()
        )));
    }
    let mut f = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = format!("{:x}", hasher.finalize());
    if digest != UBUNTU_ROOTFS_SHA256 {
        return Err(CoreError::InvalidPath("SHA-256 rootfs tidak cocok".into()));
    }
    Ok(())
}

/// Ekstrak arsip terverifikasi ke staging lalu swap atomik ke `distros/rootfs`.
pub fn install_rootfs(cfg: &Config, archive: &Path) -> Result<serde_json::Value> {
    verify_archive(archive)?;
    let distros = cfg.files_dir.join("distros");
    let stage = distros.join(".rootfs_stage");
    let old = distros.join(".rootfs_old");
    let target = cfg.rootfs_dir();
    fs::create_dir_all(&distros)?;
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    fs::create_dir_all(&stage)?;

    let gz = GzDecoder::new(fs::File::open(archive)?);
    let mut tar = tar::Archive::new(gz);
    for entry in tar.entries().map_err(CoreError::Io)? {
        let mut entry = entry.map_err(CoreError::Io)?;
        let rel = entry.path().map_err(CoreError::Io)?.into_owned();
        let path = rel.display().to_string();
        if entry.header().entry_type() == tar::EntryType::Link {
            // Android menolak hardlink di app-private storage; salin isinya.
            let link = entry
                .link_name()
                .map_err(CoreError::Io)?
                .unwrap_or_default()
                .into_owned();
            if link.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                return Err(CoreError::InvalidPath(format!("hardlink tidak aman: {path}")));
            }
            fs::copy(stage.join(&link), stage.join(&rel)).map_err(|e| {
                CoreError::InvalidPath(format!("salin hardlink {path} ← {}: {e}", link.display()))
            })?;
        } else {
            entry
                .unpack_in(&stage)
                .map_err(|e| CoreError::InvalidPath(format!("ekstrak {path}: {e:?}")))?;
        }
    }

    // Konfigurasi dasar agar proot + bash dapat langsung dipakai.
    fs::create_dir_all(stage.join("tmp")).ok();
    fs::set_permissions(
        stage.join("tmp"),
        std::os::unix::fs::PermissionsExt::from_mode(0o1777),
    )
    .ok();
    fs::create_dir_all(stage.join("root")).ok();
    fs::create_dir_all(stage.join("dev/shm")).ok();
    fs::write(stage.join("etc/hostname"), "rustpe\n").ok();
    fs::write(
        stage.join("etc/resolv.conf"),
        "nameserver 8.8.8.8\nnameserver 1.1.1.1\n",
    )
    .ok();
    fs::write(
        stage.join("etc/hosts"),
        "127.0.0.1   localhost\n127.0.1.1   rustpe\n::1         localhost ip6-localhost ip6-loopback\n",
    )
    .ok();

    if !stage.join("etc/passwd").is_file() || !stage.join("usr/bin/bash").is_file() {
        let _ = fs::remove_dir_all(&stage);
        return Err(CoreError::InvalidPath("rootfs tidak memiliki etc/passwd atau usr/bin/bash".into()));
    }

    // Swap atomik: rootfs lama dipindah dulu, stage menjadi rootfs aktif.
    if old.exists() {
        let _ = fs::remove_dir_all(&old);
    }
    if target.exists() {
        if let Err(e) = fs::rename(&target, &old) {
            let _ = fs::remove_dir_all(&stage);
            return Err(CoreError::Io(e));
        }
    }
    if let Err(e) = fs::rename(&stage, &target) {
        if old.exists() {
            let _ = fs::rename(&old, &target);
        }
        return Err(CoreError::Io(e));
    }
    let _ = fs::remove_dir_all(&old);
    Ok(rootfs_status(cfg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn spec_falls_back_to_android_shell_without_rootfs() {
        let cfg = Config::new("/data/local/tmp/rustpe-test-missing-rootfs");
        let spec = default_spec(&cfg, None, 100, 30);
        assert_eq!(spec.program, "/system/bin/sh");
        assert!(!spec.rootfs);
        assert_eq!(spec.cols, 100);
        assert_eq!(spec.rows, 30);
        assert!(spec.env.iter().any(|(k, _)| k == "TERM"));
    }

    #[test]
    fn pty_spawn_runs_command_and_captures_output() {
        let cfg = Config::new("/data/local/tmp/rustpe-test-pty");
        let _ = fs::create_dir_all(cfg.home_dir());
        let spec = SpawnSpec {
            program: "/system/bin/sh".into(),
            args: vec!["-c".into(), "printf 'rustpe-pty-ok\\n'".into()],
            env: base_env(&cfg, 80, 24),
            cwd: cfg.home_dir(),
            cols: 80,
            rows: 24,
            rootfs: false,
        };
        let info = spawn_session(&spec).expect("spawn PTY");
        let start = Instant::now();
        let mut collected = String::new();
        while start.elapsed() < Duration::from_secs(5) {
            collected.push_str(&take_output(info.id).unwrap());
            if collected.contains("rustpe-pty-ok") {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        assert!(collected.contains("rustpe-pty-ok"), "output: {collected:?}");
        close_session(info.id).unwrap();
    }

    #[test]
    fn interactive_shell_roundtrip() {
        let cfg = Config::new("/data/local/tmp/rustpe-test-pty-roundtrip");
        let _ = fs::create_dir_all(cfg.home_dir());
        let env = base_env(&cfg, 80, 24);
        let spec = SpawnSpec {
            program: "/system/bin/sh".into(),
            args: vec!["-i".into()],
            env,
            cwd: cfg.home_dir(),
            cols: 80,
            rows: 24,
            rootfs: false,
        };
        let info = spawn_session(&spec).expect("spawn interactive shell");
        let start = Instant::now();
        let mut prompt_out = String::new();
        let mut got_prompt = false;
        while start.elapsed() < Duration::from_secs(3) {
            prompt_out.push_str(&take_output(info.id).unwrap());
            if !prompt_out.is_empty() {
                got_prompt = true;
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        assert!(got_prompt, "prompt tidak muncul: {prompt_out:?}");
        write_input(info.id, "printf PTYROUNDTRIP\\n\n").unwrap();
        let mut collected = String::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            collected.push_str(&take_output(info.id).unwrap());
            if collected.contains("PTYROUNDTRIP") {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        assert!(collected.contains("PTYROUNDTRIP"), "output: {collected:?}");
        close_session(info.id).unwrap();
    }

    #[test]
    fn install_info_contains_pinned_rootfs() {
        let cfg = Config::new("/data/local/tmp/rustpe-test-info");
        let info = install_info(&cfg);
        assert_eq!(info["sha256"], UBUNTU_ROOTFS_SHA256);
        assert_eq!(info["size"], UBUNTU_ROOTFS_BYTES);
        assert!(info["url"].as_str().unwrap().starts_with("https://"));
        assert_eq!(info["installed"], false);
    }

    /// Uji ekstraksi nyata bila arsip tersedia di lingkungan lokal (di-skip di CI).
    #[test]
    fn extracts_pinned_rootfs_when_archive_available() {
        let Ok(archive) = std::env::var("RUSTPE_ROOTFS_ARCHIVE") else {
            return;
        };
        let archive = Path::new(&archive);
        if !archive.is_file() {
            return;
        }
        verify_archive(archive).expect("SHA-256 pinned cocok");
        let base = std::env::var("RUSTPE_ROOTFS_TEST_DIR")
            .unwrap_or_else(|_| "/data/local/tmp/rustpe-test-extract".into());
        let cfg = Config::new(&base);
        let status = install_rootfs(&cfg, archive).expect("ekstraksi rootfs");
        assert_eq!(status["rootfs_ready"], true);
        assert!(cfg.rootfs_dir().join("bin/bash").is_file());
        assert!(cfg.rootfs_dir().join("etc/passwd").is_file());
        assert_eq!(fs::read_to_string(cfg.rootfs_dir().join("etc/hostname")).unwrap(), "rustpe\n");
    }
}
