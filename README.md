# RustPE (`com.fc.rustpe`)

Implementasi ulang AndroidPE v2.0-14 sebagai aplikasi **hybrid Kotlin + Rust**:
shell Android (UI, izin, service) + core Rust (`librustpe_core.so`) lewat JNI.

Status: **M2 — explorer + editor tree-sitter + mirror 1 sesi live Termux**.

## Struktur
```
app/src/main/java/com/fc/rustpe/   # Kotlin shell
  bridge/NativeCore.kt             # JNI + envelope JSON + tipe FsEntry/HighlightSpan/PtySessionInfo/MirrorInfo
  RustPEApplication.kt             # inisialisasi core saat Application.onCreate
  MainActivity.kt                  # explorer + editor + panel terminal ANSI
  service/SessionsService.kt       # foreground service mirror Termux + PTY fallback
app/src/main/assets/tree-sitter-queries/  # highlights.scm dari AndroidPE (7 bahasa)
app/src/main/assets/termux/termux_mirror.py  # klien mirror sisi Termux (disajikan via loopback)
rust/                              # Cargo workspace
  common/  config, error
  fs/      explorer (list_dir, find_files, read/write)
  editor/  Document + tree-sitter highlight (C, C++, Java, JSON, Kotlin, Python, XML)
  terminal/ mirror socket loopback + PTY (`openpty` + fork/exec) fallback
  lsp/     JSON-RPC 2.0 (M3: transport & method)
  core/    JNI_OnLoad + register_native_methods (25 method)
scripts/build-rust.sh              # build .so → jniLibs/arm64-v8a
scripts/copy-assets.sh             # salin aset reusable dari AndroidPE
.github/workflows/android.yml     # build core + APK di GitHub Actions
```

## Yang sudah ada di M1
- Explorer: navigasi direktori, `..`, buka file, buat file baru, tombol `Storage`
  untuk meminta akses seluruh storage (Android 11+); fallback ke `filesDir`.
- Editor: `EditText` monospace dengan pewarnaan syntax dari tree-sitter
  (`highlights.scm` dari AndroidPE di-`include_str!` ke dalam `.so`),
  disimpan kembali lewat `nativeWriteText` (maks 4 MB per file).
- Bahasa: C, C++, Java, JSON, Kotlin (`tree-sitter-kotlin-ng`), Python, XML.
- Bridge: seluruh method M1 memakai envelope JSON `{"ok":true,"data":...}`
  sehingga error Rust ditampilkan sebagai pesan di UI, bukan crash.

## Yang sudah ada di M2 — Mirror 1 Sesi Termux
- **Tanpa root, tanpa proot, tanpa chroot, tanpa menyalin filesystem Termux.**
  Termux yang sudah terpasang tetap menjadi sumber lingkungan shell (`pkg`, `apt`,
  `python3`, `$PREFIX`, dll.); RustPE hanya menampilkan dan mengirim input ke
  **satu sesi live**.
- `SessionsService` foreground service (`specialUse`) menjalankan server Rust di
  `127.0.0.1:<port>` dengan token acak 32-hex per sesi, dua koneksi: data PTY
  dan kontrol `RESIZE`, plus endpoint statis `GET /termux_mirror.py` untuk
  menyajikan script klien dari assets.
- Panel terminal menampilkan perintah siap tempel:
  ```
  curl -fsS http://127.0.0.1:<port>/termux_mirror.py -o $PREFIX/tmp/termux_mirror.py && python3 $PREFIX/tmp/termux_mirror.py <port> <token>
  ```
  dijalankan langsung di Termux sebagai user Termux. Tombol `Cmd` menyalin
  perintah, `Script` menyalin isi script, `Reset` memulai ulang listener.
- Script `termux_mirror.py` (Python 3 bawaan Termux) membuka `pty.fork()` dengan
  `bash --login -i` memakai environment Termux asli, `TIOCSWINSZ`, lalu
  menjembatannya dua arah ke socket RustPE; saat socket putus PTY ditutup
  bersih (`SIGHUP`).
- Handshake wajib `RUSTPE1 <token> <cols> <rows>` + `CTRL <token>`, hanya satu
  sesi aktif, only loopback; parser ANSI/VT100 ringkas (SGR 16 warna, CR/LF/BS/TAB)
  dipakai ulang di `MainActivity`.
- PTY Rust lokal (`/system/bin/sh -i`) tetap tersedia sebagai fallback.

## Verifikasi
- `cargo test --offline` di `rust/` → semua unit test lulus (7 query tree-sitter,
  uji PTY `fork`/`execve` + roundtrip input/output, serta uji mirror: script asset
  via HTTP loopback, penolakan token salah, handshake, `RESIZE`, relay dua arah,
  dan batas UTF-8).
- `./scripts/build-rust.sh --offline` → `librustpe_core.so` arm64 dengan
  `JNI_OnLoad` dan 25 method terdaftar.
- GitHub Actions (`gradle assembleDebug`) membangun APK lengkap.

## Build
Build dilakukan di GitHub Actions pada setiap push ke `main`; unduh artifact
`RustPE-arm64-v8a-debug` dari halaman Actions. Untuk build lokal butuh
Android SDK platform 35 + NDK + Gradle 8.9, lalu:
```bash
./scripts/build-rust.sh --offline
gradle assembleDebug
```

## Catatan keamanan
`auto_update_scripts` default **false** di `rustpe_common::Config`; tidak ada
pembaruan skrip otomatis, unduhan otomatis, atau `curl | bash`. Script klien
diambil dari listener loopback RustPE sendiri lalu ditulis ke `$PREFIX/tmp`
sebelum dijalankan di Termux. Tidak ada akses root atau modifikasi filesystem
Termux.

## Rencana berikutnya
- M3: klien LSP (stdio/loopback) + `initialize`/`completion`/`diagnostics`
- M4: integrasi UI + preferences + APK signed
