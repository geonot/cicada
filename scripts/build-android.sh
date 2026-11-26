#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
: "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to an installed NDK}"
command -v cargo-ndk >/dev/null || cargo install cargo-ndk --locked
out=dist/android
rm -rf "$out"
mkdir -p "$out/src/main/kotlin" "$out/src/main/jniLibs"

rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -t x86 --platform 24 -o "$out/src/main/jniLibs" \
  build -p cicada-ffi --release

cp -r bindings/kotlin/uniffi "$out/src/main/kotlin/"
cat > "$out/build.gradle.kts" <<'EOF'
plugins {
    id("com.android.library")
    kotlin("android")
}

android {
    namespace = "app.cicada.ffi"
    compileSdk = 35
    defaultConfig { minSdk = 24 }
}

dependencies {
    implementation("net.java.dev.jna:jna:5.15.0@aar")
}
EOF
echo "Android library module: $out"
