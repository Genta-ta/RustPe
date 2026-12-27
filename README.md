# RustPE (`com.fc.rustpe`)

Implementasi ulang AndroidPE v2.0-14 sebagai aplikasi **hybrid Kotlin + Rust**:
shell Android (UI, izin, service) + core Rust (`librustpe_core.so`) lewat JNI.

Status: **M2 — explorer + editor tree-sitter + terminal PTY/proot**.

## Struktur
```
app/src/main/java/com/fc/rustpe/   # Kotlin shell
  bridge/NativeCore.kt             # JNI + envelope JSON + tipe FsEntry/HighlightSpan/PtySessionInfo
  RustPEApplication.kt             # inisialisasi core saat Application.onCreate
  MainActivity.kt                  # explorer + editor + panel terminal ANSI
  service/SessionsService.kt       # foreground service PTY + deployment proot
  service/RootfsInstaller.kt       # instalasi otomatis Ubuntu rootfs (first run)
app/src/main/assets/tree-sitter-queries/  # highlights.scm dari AndroidPE (7 bahasa)
app/src/main/assets/terminal/root/        # proot + libtalloc.so.2 dari AndroidPE
rust/                              # Cargo workspace
  common/  config, error
  fs/      explorer (list_dir, find_files, read/write)
  editor/  Document + tree-sitter highlight (C, C++, Java, JSON, Kotlin, Python, XML)
  terminal/ PTY (`openpty` + fork/exec), proot/rootfs, session manager
  lsp/     JSON-RPC 2.0 (M3: transport & method)
  core/    JNI_OnLoad + register_native_methods (22 method)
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

## Yang sudah ada di M2
- `SessionsService` foreground service (`specialUse`): menyalin `proot` +
  `libtalloc.so.2` dari assets ke `filesDir/usr` sekali saja.
- **Instalasi otomatis rootfs Ubuntu arm64 saat pertama kali app dibuka**:
  `RootfsInstaller` mengunduh arsip yang dipin dari release AndroidPE-Packages
  (`ubuntu-arm64.tar.gz`, 29.865.086 byte, SHA-256
  `7b2dced6dd56ad5e4a813fa25c8de307b655fdabc6ea9213175a92c48dabb048`),
  memverifikasi ukuran + hash di Rust, lalu mengekstrak secara atomik ke
  `filesDir/distros/rootfs` (hardlink diganti salinan karena Android menolak
  hardlink). Progres tampil di notifikasi dan status terminal; bila gagal,
  terminal tetap memakai Android shell dan bisa dicoba ulang lewat tombol `Term`.
- PTY Rust memakai `openpty` + `fork`/`execve` dengan `TIOCSWINSZ` dan thread
  pembaca output; session bisa dibuat banyak, di-resize, ditutup, dan di-poll.
- Jika rootfs Ubuntu sudah terpasang, shell dijalankan lewat
  `proot --rootfs=... --change-id=0:0 /usr/bin/env -i /bin/bash --login -i`
  dengan bind `/dev`, `/proc`, `/sys`, `/apex`, `/system`, `/vendor`, `/product`,
  `/sdcard`, dan `filesDir`. Jika belum ada, fallback ke `/system/bin/sh -i`.
- Panel terminal di MainActivity: input via IME, tombol `Enter`/`^C`/`Tab`/`New`/`Close`,
  perender ANSI SGR (16 warna), CR/LF/BS/TAB, dan scrollback 300 baris.

## Verifikasi
- `cargo test --offline` di `rust/` → semua unit test lulus (termasuk 7 query
  bawaan, uji PTY `fork`/`execve` + roundtrip input/output, verifikasi SHA-256,
  dan ekstraksi arsip rootfs yang dipin).
- `./scripts/build-rust.sh --offline` → `librustpe_core.so` arm64 dengan `JNI_OnLoad`
  dan 22 method terdaftar.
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
Berbeda dari AndroidPE, `auto_update_scripts` default **false** di
`rustpe_common::Config`; pembaruan skrip jarak jauh tidak berjalan otomatis.
Satu-satunya unduhan otomatis adalah arsip rootfs Ubuntu yang pin URL + SHA-256
dan diverifikasi sebelum diekstraksi; tidak ada `curl | bash` maupun eksekusi
skrip dari remote.

## Rencana berikutnya
- M3: klien LSP (stdio/loopback) + `initialize`/`completion`/`diagnostics`
- M4: integrasi UI + preferences + APK signed
