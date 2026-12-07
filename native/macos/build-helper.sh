#!/bin/bash
set -euo pipefail

native="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$native/../.." && pwd)"
sources="$native/Sources/RelayNestNative"
output="${1:-"$root/build/relaynest-macos/RelayNestHelper"}"
output_dir="$(dirname "$output")"
mkdir -p "$output_dir"
stage="$(mktemp -d "$output_dir/.helper.XXXXXXXX")"
trap 'rm -rf "$stage"' EXIT

build_arch() {
    local arch="$1"
    local executable="$2"
    xcrun --sdk macosx swiftc -swift-version 5 -O \
        -target "$arch-apple-macosx26.0" \
        "$native/helper/main.swift" "$sources"/Shared/*.swift "$sources"/Helper/*.swift \
        -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __info_plist \
        -Xlinker "$native/RelayNestHelper-Info.plist" \
        -o "$executable"
}

helper="$stage/RelayNestHelper"
case "${TAURI_ENV_TARGET_TRIPLE:-$(uname -m)}" in
    aarch64-apple-darwin | arm64)
        build_arch arm64 "$helper"
        ;;
    x86_64-apple-darwin | x86_64)
        build_arch x86_64 "$helper"
        ;;
    universal-apple-darwin)
        build_arch arm64 "$stage/arm64"
        build_arch x86_64 "$stage/x86_64"
        xcrun lipo -create "$stage/arm64" "$stage/x86_64" -output "$helper"
        ;;
    *)
        printf 'Unsupported macOS helper target: %s\n' "$TAURI_ENV_TARGET_TRIPLE" >&2
        exit 1
        ;;
esac

# Tauri copies macOS.files verbatim. Sign the tool before the outer app is sealed.
identity="${APPLE_SIGNING_IDENTITY:--}"
sign_flags=(--force --sign "$identity" --identifier io.github.shen-zhihao.RelayNest.helper)
if [[ "$identity" == "-" ]]; then
    sign_flags+=(--timestamp=none)
else
    sign_flags+=(--options runtime --timestamp)
fi
/usr/bin/codesign "${sign_flags[@]}" "$helper"
mv -f "$helper" "$output"
