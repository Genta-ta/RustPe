# RustPE (`com.fc.rustpe`)

Implementasi ulang AndroidPE v2.0-14 sebagai aplikasi **hybrid Kotlin + Rust**:
shell Android (UI, izin, service) + core Rust (`librustpe_core.so`) lewat JNI.

Status: **M0 — skeleton + JNI bridge**.

## Struktur
```
app/src/main/java/com/fc/rustpe/   # Kotlin shell
  bridge/NativeCore.kt             # System.loadLibrary("rustpe_core")
  RustPEApplication.kt, MainActivity.kt
  service/SessionsService.kt       # placeholder M2 (proot/rootfs)
rust/                              # Cargo workspace
  common/  config, error
  fs/      explorer (list_dir, find_files, read/write)
  editor/  Document / EditorEngine (M1: tree-sitter)
  terminal/ PtySession (M2: PTY + proot)
  lsp/     JSON-RPC 2.0 (M3: transport & method)
  core/    JNI_OnLoad + register_native_methods
scripts/build-rust.sh              # build .so → jniLibs/arm64-v8a
scripts/copy-assets.sh             # salin aset reusable dari AndroidPE
```

## Verifikasi yang sudah lolos
- `cargo test --offline` di `rust/` → semua unit test lulus.
- `cargo build --release -p rustpe_core` → `librustpe_core.so` (aarch64-linux-android) dengan simbol `JNI_OnLoad`.

## Prasyarat untuk build APK
Belum tersedia di lingkungan Termux ini:
- Android SDK (platform 35) + build-tools + NDK (untuk `arm64-v8a`)
- Gradle 8.9 + Android Gradle Plugin 8.7.3 + Kotlin 2.0.21

Siapkan `ANDROID_HOME`/`ANDROID_SDK_ROOT` dan `local.properties` (`sdk.dir=...`),
lalu:
```bash
./scripts/build-rust.sh --offline
ANDROIDPE_ROOT=../ ./scripts/copy-assets.sh   # opsional, aset besar
gradle wrapper --gradle-version 8.9
./gradlew assembleDebug
```

## Catatan keamanan
Berbeda dari AndroidPE, `auto_update_scripts` default **false** di
`rustpe_common::Config`; pembaruan skrip jarak jauh tidak berjalan otomatis.

## Rencana berikutnya
- M1: explorer + editor tree-sitter memakai `assets/tree-sitter-queries`
- M2: PTY + proot/rootfs di `SessionsService`
- M3: klien LSP (stdio/loopback) + `initialize`/`completion`/`diagnostics`
- M4: integrasi UI + preferences + APK signed
