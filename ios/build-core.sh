#!/usr/bin/env bash
# Ortak çekirdeği iPhone ve simülatör için derler; Xcode projesinden önce çalışır.
set -euo pipefail
cd "$(dirname "$0")"

export IPHONEOS_DEPLOYMENT_TARGET=17.0
MIMIR_APP_VERSION="$(sed -n 's/.*MARKETING_VERSION: "\(.*\)"/\1/p' project.yml)"
export MIMIR_APP_VERSION

rustup target add aarch64-apple-ios aarch64-apple-ios-sim
libs=()
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
  (cd ../desktop && cargo build --locked --release -p mimir-ios --target "$target")
  libs+=(-library "../desktop/target/$target/release/libmimir_ios.a" -headers ../desktop/ios/include)
done
rm -rf MimirCore.xcframework
xcodebuild -create-xcframework "${libs[@]}" -output MimirCore.xcframework
