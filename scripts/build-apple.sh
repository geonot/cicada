#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
out=dist/apple
rm -rf "$out"
mkdir -p "$out/headers" "$out/ios-sim" "$out/macos"

for t in aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target add "$t"
  cargo build -p cicada-ffi --release --target "$t"
done

lib=libcicada_ffi.a
lipo -create target/aarch64-apple-ios-sim/release/$lib target/x86_64-apple-ios/release/$lib -output "$out/ios-sim/$lib"
lipo -create target/aarch64-apple-darwin/release/$lib target/x86_64-apple-darwin/release/$lib -output "$out/macos/$lib"

cp bindings/swift/cicada_ffiFFI.h "$out/headers/"
cp bindings/swift/cicada_ffiFFI.modulemap "$out/headers/module.modulemap"

xcodebuild -create-xcframework \
  -library target/aarch64-apple-ios/release/$lib -headers "$out/headers" \
  -library "$out/ios-sim/$lib" -headers "$out/headers" \
  -library "$out/macos/$lib" -headers "$out/headers" \
  -output "$out/CicadaFFI.xcframework"

mkdir -p "$out/Sources/Cicada"
cp bindings/swift/cicada_ffi.swift "$out/Sources/Cicada/"
cat > "$out/Package.swift" <<'EOF'
// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "Cicada",
    platforms: [.iOS(.v15), .macOS(.v12)],
    products: [.library(name: "Cicada", targets: ["Cicada"])],
    targets: [
        .binaryTarget(name: "cicada_ffiFFI", path: "CicadaFFI.xcframework"),
        .target(name: "Cicada", dependencies: ["cicada_ffiFFI"]),
    ]
)
EOF
echo "Swift package: $out"
