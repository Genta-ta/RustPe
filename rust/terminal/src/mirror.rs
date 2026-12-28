//! Jembatan socket loopback antara RustPE dan satu sesi live Termux.
//!
//! RustPE membuka TCP listener di `127.0.0.1:<port>` dengan token acak per sesi.
//! Script Python yang disajikan dari assets (`termux_mirror.py`) dijalankan user
//! di dalam Termux tanpa root: ia membuka PTY `bash --login -i` memakai
//! environment Termux asli lalu menghubungkan data + kontrol ke listener ini.
//! Tidak ada proot, chroot, root, atau penyalinan filesystem Termux.

use rustpe_common::{CoreError, Result};
use serde::Serialize;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Script klien yang disajikan lewat `GET /termux_mirror.py` dan tombol Copy.
pub const TERMUX_MIRROR_SCRIPT: &str =
    include_str!("../../../app/src/main/assets/termux/termux_mirror.py");

const MAX_OUTPUT_BUFFER: usize = 512 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(4);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const POLL_TIMEOUT_MS: i32 = 100;

#[derive(Debug, Clone, Serialize)]
pub struct MirrorStatus {
    pub port: u16,
    pub token: String,
    pub connected: bool,
    pub cols: u16,
    pub rows: u16,
    pub command: String,
}

pub struct MirrorState {
    connected: AtomicBool,
    data: Mutex<Option<TcpStream>>,
    control: Mutex<Option<TcpStream>>,
    output: Mutex<Vec<u8>>,
    incomplete: Mutex<Vec<u8>>,
    cols: AtomicU16,
    rows: AtomicU16,
}

impl MirrorState {
    fn new() -> Self {
        Self {
            connected: AtomicBool::new(false),
            data: Mutex::new(None),
            control: Mutex::new(None),
            output: Mutex::new(Vec::new()),
            incomplete: Mutex::new(Vec::new()),
            cols: AtomicU16::new(80),
            rows: AtomicU16::new(24),
        }
    }

    fn status(&self, port: u16, token: &str) -> MirrorStatus {
        MirrorStatus {
            port,
            token: token.to_string(),
            connected: self.connected.load(Ordering::Acquire),
            cols: self.cols.load(Ordering::Relaxed),
            rows: self.rows.load(Ordering::Relaxed),
            command: mirror_command(port, token),
        }
    }
}

/// Perintah siap tempel yang ditampilkan di panel terminal RustPE.
///
/// Script diambil dari listener loopback RustPE sendiri lalu disimpan di
/// `$PREFIX/tmp` Termux sebelum dijalankan (bukan `curl | python`).
pub fn mirror_command(port: u16, token: &str) -> String {
    format!(
        "curl -fsS http://127.0.0.1:{port}/termux_mirror.py -o $PREFIX/tmp/termux_mirror.py && $PREFIX/bin/python3 $PREFIX/tmp/termux_mirror.py {port} {token}"
    )
}

pub struct MirrorServer {
    // Dipegang agar listener tetap hidup; thread accept memakai clone-nya.
    _listener: TcpListener,
    port: u16,
    token: String,
    state: Arc<MirrorState>,
    stop: Arc<AtomicBool>,
}

static SERVER: OnceLock<Mutex<Option<MirrorServer>>> = OnceLock::new();

fn server_slot() -> &'static Mutex<Option<MirrorServer>> {
    SERVER.get_or_init(|| Mutex::new(None))
}

fn random_token() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15);
    let mut x = now
        ^ ((unsafe { libc::getpid() } as u64) << 32)
        ^ COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut out = String::with_capacity(32);
    for _ in 0..4 {
        // splitmix64
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        out.push_str(&format!("{:08x}", z as u32));
    }
    out
}

/// Mulai (atau mulai ulang) server mirror pada port loopback bebas.
pub fn start() -> Result<MirrorStatus> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(CoreError::Io)?;
    listener.set_nonblocking(true).map_err(CoreError::Io)?;
    let port = listener.local_addr().map_err(CoreError::Io)?.port();
    let token = random_token();
    let state = Arc::new(MirrorState::new());
    let stop = Arc::new(AtomicBool::new(false));

    let accept_listener = listener.try_clone().map_err(CoreError::Io)?;
    let accept_state = state.clone();
    let accept_stop = stop.clone();
    thread::Builder::new()
        .name("rustpe-mirror-accept".into())
        .spawn(move || accept_loop(accept_listener, accept_state, accept_stop))
        .map_err(|e| CoreError::Io(std::io::Error::other(e)))?;

    let server = MirrorServer {
        _listener: listener,
        port,
        token: token.clone(),
        state: state.clone(),
        stop,
    };
    let mut slot = server_slot().lock().unwrap();
    if let Some(old) = slot.take() {
        old.stop.store(true, Ordering::Release);
    }
    *slot = Some(server);
    Ok(state.status(port, &token))
}

pub fn stop() {
    if let Some(old) = server_slot().lock().unwrap().take() {
        old.stop.store(true, Ordering::Release);
    }
}

fn with_server<T>(f: impl FnOnce(&MirrorServer) -> Result<T>) -> Result<T> {
    let slot = server_slot().lock().unwrap();
    let server = slot.as_ref().ok_or_else(|| {
        CoreError::InvalidPath("server mirror belum dijalankan".into())
    })?;
    f(server)
}

pub fn status() -> Result<MirrorStatus> {
    with_server(|s| Ok(s.state.status(s.port, &s.token)))
}

pub fn script() -> &'static str {
    TERMUX_MIRROR_SCRIPT
}

/// Kirim input UTF-8 ke PTY Termux lewat koneksi data.
pub fn write(data: &str) -> Result<usize> {
    with_server(|s| {
        let mut guard = s.state.data.lock().unwrap();
        let stream = guard
            .as_mut()
            .ok_or_else(|| CoreError::InvalidPath("Termux belum tersambung".into()))?;
        stream
            .write_all(data.as_bytes())
            .map_err(CoreError::Io)?;
        Ok(data.len())
    })
}

/// Ambil output terkumpul, menjaga urutan UTF-8 yang terpotong di tengah paket.
pub fn take_output() -> Result<String> {
    with_server(|s| {
        let mut buf = s.state.output.lock().unwrap();
        let mut tail = s.state.incomplete.lock().unwrap();
        let mut bytes = std::mem::take(&mut *tail);
        bytes.append(&mut buf);
        let (text, rest) = split_utf8_safe(bytes);
        *tail = rest;
        Ok(text)
    })
}

/// Ubah ukuran terminal dan kirim `RESIZE` ke koneksi kontrol Termux.
pub fn resize(cols: u16, rows: u16) -> Result<()> {
    let cols = clamp_dim(cols, 80);
    let rows = clamp_dim(rows, 24);
    with_server(|s| {
        s.state.cols.store(cols, Ordering::Relaxed);
        s.state.rows.store(rows, Ordering::Relaxed);
        let mut guard = s.state.control.lock().unwrap();
        if let Some(stream) = guard.as_mut() {
            let msg = format!("RESIZE {cols} {rows}\n");
            stream.write_all(msg.as_bytes()).map_err(CoreError::Io)?;
        }
        Ok(())
    })
}

fn clamp_dim(v: u16, default: u16) -> u16 {
    if (1..=500).contains(&v) {
        v
    } else {
        default
    }
}

fn is_incomplete_utf8_prefix(tail: &[u8]) -> bool {
    match tail {
        [a] => (a & 0xe0) == 0xc0 || (a & 0xf0) == 0xe0 || (a & 0xf8) == 0xf0,
        [a, _] => (a & 0xf0) == 0xe0 || (a & 0xf8) == 0xf0,
        [a, _, _] => (a & 0xf8) == 0xf0,
        _ => false,
    }
}

fn split_utf8_safe(bytes: Vec<u8>) -> (String, Vec<u8>) {
    if let Ok(s) = std::str::from_utf8(&bytes) {
        return (s.to_string(), Vec::new());
    }
    // Tahan 1..3 byte terakhir hanya bila benar-benar awal karakter multibyte.
    let max_tail = bytes.len().min(3);
    for keep in 1..=max_tail {
        let cut = bytes.len() - keep;
        if is_incomplete_utf8_prefix(&bytes[cut..])
            && std::str::from_utf8(&bytes[..cut]).is_ok()
        {
            return (
                String::from_utf8_lossy(&bytes[..cut]).into_owned(),
                bytes[cut..].to_vec(),
            );
        }
    }
    (String::from_utf8_lossy(&bytes).into_owned(), Vec::new())
}

fn accept_loop(
    listener: TcpListener,
    state: Arc<MirrorState>,
    stop: Arc<AtomicBool>,
) {
    let fd = std::os::fd::AsRawFd::as_raw_fd(&listener);
    while !stop.load(Ordering::Acquire) {
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let pr = unsafe { libc::poll(&mut pfd, 1, POLL_TIMEOUT_MS) };
        if pr <= 0 {
            continue;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let s = state.clone();
                let _ = thread::Builder::new()
                    .name("rustpe-mirror-conn".into())
                    .spawn(move || handle_connection(stream, s));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(_) => break,
        }
    }
}

fn read_line(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(128);
    let mut byte = [0u8; 1];
    while buf.len() < 256 {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                if byte[0] == b'\n' {
                    break;
                }
                if byte[0] != b'\r' {
                    buf.push(byte[0]);
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    String::from_utf8(buf).ok()
}

fn handle_connection(mut stream: TcpStream, state: Arc<MirrorState>) -> Result<()> {
    let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    let Some(line) = read_line(&mut stream) else {
        return Ok(());
    };
    let mut parts = line.split_whitespace();
    match parts.next() {
        Some("GET") => {
            if parts.next() != Some("/termux_mirror.py") {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\n\r\n");
                return Ok(());
            }
            let body = TERMUX_MIRROR_SCRIPT.as_bytes();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/x-python; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            if stream.write_all(header.as_bytes()).is_ok()
                && stream.write_all(body).is_ok()
            {
                let _ = stream.flush();
            }
        }
        Some("RUSTPE1") => {
            let token = parts.next().unwrap_or("");
            let cols = parts.next().and_then(|s| s.parse::<u16>().ok()).unwrap_or(80);
            let rows = parts.next().and_then(|s| s.parse::<u16>().ok()).unwrap_or(24);
            let expected = with_server(|s| Ok(s.token.clone())).unwrap_or_default();
            if token != expected {
                let _ = stream.write_all(b"ERR token tidak cocok\n");
                return Ok(());
            }
            if state.connected.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
                let _ = stream.write_all(b"ERR sudah ada sesi mirror aktif\n");
                return Ok(());
            }
            state.cols.store(clamp_dim(cols, 80), Ordering::Relaxed);
            state.rows.store(clamp_dim(rows, 24), Ordering::Relaxed);
            let _ = stream.set_nodelay(true);
            let _ = stream.set_read_timeout(None);
            let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
            if stream.write_all(b"OK\n").is_err() {
                state.connected.store(false, Ordering::Release);
                return Ok(());
            }
            let writer = stream.try_clone().map_err(CoreError::Io)?;
            *state.data.lock().unwrap() = Some(writer);
            data_loop(&mut stream, state.clone());
            state.connected.store(false, Ordering::Release);
            *state.data.lock().unwrap() = None;
        }
        Some("CTRL") => {
            let token = parts.next().unwrap_or("");
            let expected = with_server(|s| Ok(s.token.clone())).unwrap_or_default();
            if token != expected {
                let _ = stream.write_all(b"ERR token tidak cocok\n");
                return Ok(());
            }
            let _ = stream.set_read_timeout(None);
            let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
            if stream.write_all(b"OK\n").is_err() {
                return Ok(());
            }
            let writer = stream.try_clone().map_err(CoreError::Io)?;
            *state.control.lock().unwrap() = Some(writer);
            // Tahan koneksi kontrol tetap terbuka sampai Termux menutupnya.
            let mut probe = [0u8; 1];
            while stream.read(&mut probe).unwrap_or(0) > 0 {}
            *state.control.lock().unwrap() = None;
        }
        _ => {
            let _ = stream.write_all(b"ERR protokol tidak dikenal\n");
        }
    }
    Ok(())
}

fn data_loop(stream: &mut TcpStream, state: Arc<MirrorState>) {
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let mut out = state.output.lock().unwrap();
                if out.len() >= MAX_OUTPUT_BUFFER {
                    let drop = (out.len() + n - MAX_OUTPUT_BUFFER).min(out.len());
                    out.drain(..drop);
                }
                out.extend_from_slice(&buf[..n]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_contains_port_and_token() {
        let cmd = mirror_command(41234, "deadbeef");
        assert!(cmd.contains("127.0.0.1:41234"));
        assert!(cmd.contains("deadbeef"));
        assert!(cmd.contains("termux_mirror.py"));
    }

    #[test]
    fn script_sets_up_pty_and_termux_shell() {
        assert!(TERMUX_MIRROR_SCRIPT.contains("pty.fork()"));
        assert!(TERMUX_MIRROR_SCRIPT.contains("--login"));
        assert!(TERMUX_MIRROR_SCRIPT.contains("TIOCSWINSZ"));
        assert!(TERMUX_MIRROR_SCRIPT.contains("RUSTPE1"));
    }

    #[test]
    fn utf8_boundary_is_preserved() {
        let mut bytes = "hai ".as_bytes().to_vec();
        bytes.extend_from_slice(&"😀".as_bytes()[..2]);
        let (text, rest) = split_utf8_safe(bytes);
        assert_eq!(text, "hai ");
        assert_eq!(rest.len(), 2);
        let mut full = rest;
        full.extend_from_slice(&"😀".as_bytes()[2..]);
        assert_eq!(split_utf8_safe(full).0, "😀");
    }

    #[test]
    fn handshake_and_relay_over_loopback() {
        let st = start().expect("start mirror");
        assert!(!st.connected);
        assert_eq!(st.token.len(), 32);

        // Script asset tersedia via HTTP loopback.
        let mut http = TcpStream::connect(("127.0.0.1", st.port)).unwrap();
        http.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        http.write_all(b"GET /termux_mirror.py\n").unwrap();
        let mut response = String::new();
        http.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("pty.fork()"));

        // Token salah ditolak.
        let mut bad = TcpStream::connect(("127.0.0.1", st.port)).unwrap();
        bad.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        bad.write_all(b"RUSTPE1 wrongtoken 80 24\n").unwrap();
        let mut err = String::new();
        bad.read_to_string(&mut err).unwrap();
        assert!(err.starts_with("ERR"));

        // Handshake valid + relay dua arah.
        let mut client = TcpStream::connect(("127.0.0.1", st.port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(
            client,
            "RUSTPE1 {} 90 30\n",
            st.token
        )
        .unwrap();
        let mut ack = [0u8; 3];
        client.read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"OK\n");
        assert!(status().unwrap().connected);
        assert_eq!(status().unwrap().cols, 90);

        let mut ctrl = TcpStream::connect(("127.0.0.1", st.port)).unwrap();
        ctrl.write_all(format!("CTRL {}\n", st.token).as_bytes()).unwrap();
        let mut strict_ack = [0u8; 3];
        ctrl.read_exact(&mut strict_ack).unwrap();
        assert_eq!(&strict_ack, b"OK\n");
        resize(100, 40).unwrap();
        let mut buf = [0u8; 16];
        let n = ctrl.read(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"RESIZE 100 40\n");

        write("ping-from-rustpe\n").unwrap();
        let mut echo = [0u8; 17];
        client.read_exact(&mut echo).unwrap();
        assert_eq!(&echo, b"ping-from-rustpe\n");
        client.write_all(b"pong-from-termux\n").unwrap();
        thread::sleep(Duration::from_millis(80));
        assert!(take_output().unwrap().contains("pong-from-termux"));

        drop(ctrl);
        drop(client);
        thread::sleep(Duration::from_millis(120));
        assert!(!status().unwrap().connected);
        stop();
    }

    /// Uji penuh dengan Python3 + bash Termux asli (dijalankan manual di perangkat):
    /// `RUSTPE_TERMUX_MIRROR_TEST=1 cargo test --offline mirror::tests::termux_python_client_end_to_end`
    #[test]
    fn termux_python_client_end_to_end() {
        if std::env::var("RUSTPE_TERMUX_MIRROR_TEST").is_err() {
            return;
        }
        let st = start().expect("start mirror");
        let prefix = "/data/data/com.termux/files/usr";
        let script = format!("{prefix}/tmp/termux_mirror_rustpe_test.py");
        std::fs::write(&script, TERMUX_MIRROR_SCRIPT).expect("tulis script uji");

        let mut child = std::process::Command::new(format!("{prefix}/bin/python3"))
            .arg(&script)
            .arg(st.port.to_string())
            .arg(&st.token)
            .env("PATH", format!("{prefix}/bin:/system/bin"))
            .env("SHELL", "/system/bin/sh")
            .env("PREFIX", prefix)
            .env("HOME", "/data/data/com.termux/files/home")
            .spawn()
            .expect("jalankan python3 Termux");

        let deadline = SystemTime::now() + Duration::from_secs(12);
        while SystemTime::now() < deadline && !status().unwrap().connected {
            thread::sleep(Duration::from_millis(100));
        }
        assert!(status().unwrap().connected, "klien Python belum tersambung");
        resize(100, 40).expect("resize lewat koneksi kontrol");
        write("echo MIRROR_OK_${PREFIX}; id -un\n").expect("kirim perintah");

        let mut output = String::new();
        let deadline = SystemTime::now() + Duration::from_secs(12);
        while SystemTime::now() < deadline {
            output.push_str(&take_output().unwrap());
            if output.contains("MIRROR_OK_") {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        assert!(
            output.contains("MIRROR_OK_/data/data/com.termux/files/usr"),
            "output bash Termux tidak cocok: {output:?}"
        );
        assert!(output.contains("u0_a230"), "uid Termux tidak muncul: {output:?}");

        stop();
        let deadline = SystemTime::now() + Duration::from_secs(5);
        while SystemTime::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = child.kill();
        let _ = std::fs::remove_file(&script);
    }
}
