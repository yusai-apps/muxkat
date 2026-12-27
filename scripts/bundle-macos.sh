#!/bin/sh
# Builds target/Muxkat.app. Set CODESIGN_IDENTITY to choose a certificate.
set -eu
cd "$(dirname "$0")/.."

# Panic messages contain source paths, which would publish the name of the user who built the app.
separator=$(printf '\037')
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo${separator}--remap-path-prefix=$PWD=muxkat" \
  cargo build --release --locked

app=target/Muxkat.app
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/muxkat "$app/Contents/MacOS/Muxkat"
cp LICENSE "$app/Contents/Resources/"
python3 scripts/third-party-licenses.py "$app/Contents/Resources/THIRD-PARTY-LICENSES.txt"
sips -s format icns assets/muxkat.ico --out "$app/Contents/Resources/Muxkat.icns" >/dev/null

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Muxkat</string>
  <key>CFBundleExecutable</key><string>Muxkat</string>
  <key>CFBundleIdentifier</key><string>com.yusai-apps.muxkat</string>
  <key>CFBundleIconFile</key><string>Muxkat</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>CFBundleAllowMixedLocalizations</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

# Accessibility permission is tied to the signature. Ad-hoc signing loses it on every rebuild.
identity=${CODESIGN_IDENTITY:-$(security find-identity -v -p codesigning |
  awk '/Developer ID Application|Apple Development/ { print $2; exit }')}
codesign --force --options runtime --sign "${identity:--}" "$app"
echo "Built $app"
