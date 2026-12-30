#!/bin/bash
# Run after native and alternate-slice builds. A local ad-hoc signature makes
# the development bundle coherent. No Apple account or signing secrets.
set -euo pipefail
app="dist/NTS-3 Mouse.app"
bin="$app/Contents/MacOS/nts3-mouse"
mkdir -p "$app/Contents/MacOS"
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
test -n "$version"
lipo -create target/{x86_64,aarch64}-apple-darwin/release/nts3-mouse -output "$bin"
lipo "$bin" -verify_arch x86_64 arm64
lipo -archs "$bin"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>nts3-mouse</string>
<key>CFBundleIdentifier</key><string>io.github.fantuznet.NTS3Mouse</string>
<key>CFBundleName</key><string>NTS-3 Mouse</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict --all-architectures "$app"
"$bin" --smoke-window --snapshot
cp README.md LICENSE dist/
cp -R docs dist/
ditto -c -k --sequesterRsrc dist nts3-mouse-macos-universal.zip
