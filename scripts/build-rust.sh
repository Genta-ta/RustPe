#!/usr/bin/env bash
# Bangun librustpe_core.so untuk arm64-v8a lalu salin ke jniLibs.
# Di Termux, host Rust adalah aarch64-linux-android sehingga ini adalah
# native build (bukan cross-compile NDK). Di Linux desktop, jalankan dengan
# `cargo ndk -t arm64-v8a build --release -p rustpe_core` atau tambahkan
# target aarch64-linux-android + NDK linker.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/app/src/main/jniLibs/arm64-v8a"

cd "$ROOT/rust"
if [[ "${1:-}" == "--offline" ]]; then
    cargo build --release --offline -p rustpe_core
else
    cargo build --release -p rustpe_core
fi

mkdir -p "$OUT"
cp target/release/librustpe_core.so "$OUT/librustpe_core.so"
echo "OK: $OUT/librustpe_core.so"
