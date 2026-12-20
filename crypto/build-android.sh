#!/usr/bin/env sh
# Android için yerel kitaplıkları ve Kotlin bağlarını üretir (ikisi de depoya girmez).
# Gerekenler: cargo, cargo-ndk, ANDROID_NDK_HOME ve Android rustup hedefleri.
set -eu
cd "$(dirname "$0")"
APP=../android/app/src

cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o "$APP/main/jniLibs" build --release --locked

# Bağlar kitaplığın kendisinden okunur; bunun için ana makine derlemesi yeterli.
cargo build --locked
rm -rf "$APP/uniffi/kotlin"
cargo run --locked --features cli --bin uniffi-bindgen -- generate \
  --library target/debug/libmimir_crypto.so \
  --language kotlin --no-format \
  --out-dir "$APP/uniffi/kotlin"
