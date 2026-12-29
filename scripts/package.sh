#!/usr/bin/env bash
# Build a standalone archive without copying any user files into it.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
target=${CARGO_TARGET_DIR:-target}
mkdir -p "$target" dist
stage=$(mktemp -d "$target/package.XXXXXXXX")
name="OrbitCard-$version"
out="$stage/$name"
mkdir -p "$out/assets"
cp README.md example.json LICENSE assets/OFL.txt "$out/"
cp assets/ARTWORK.md "$out/assets/"
chmod 644 "$out/"{README.md,example.json,LICENSE,OFL.txt,assets/ARTWORK.md}
cargo build --locked --release
case "$(uname -s)" in
    Linux)
        cp "$target/release/orbit-card" "$out/orbit-card"
        cp assets/orbit.png "$out/orbit-card.png"
        "$out/orbit-card" --render "$out/example.json" "$out/Example.png"
        chmod 644 "$out/Example.png"
        archive="$name-Linux-$(uname -m).tar.gz"
        tar --owner=0 --group=0 --numeric-owner -C "$stage" -czf "$stage/$archive" "$name"
        ;;
    Darwin)
        cargo run --locked --release --example iconset -- "$stage/OrbitCard.iconset"
        app="$out/Orbit Card.app"
        mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
        exe="$app/Contents/MacOS/orbit-card"
        cp "$target/release/orbit-card" "$exe"
        iconutil -c icns -o "$app/Contents/Resources/OrbitCard.icns" "$stage/OrbitCard.iconset"
        cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
    <key>CFBundleName</key><string>Orbit Card</string>
    <key>CFBundleDisplayName</key><string>Orbit Card</string>
    <key>CFBundleIdentifier</key><string>app.orbit-card.editor</string>
    <key>CFBundleExecutable</key><string>orbit-card</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleIconFile</key><string>OrbitCard</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
        plutil -lint "$app/Contents/Info.plist"
        codesign --force --sign - "$app"
        codesign --verify --strict "$app"
        # Keep the packager's Application Support artwork out of the example.
        mkdir "$out/assets/icons"
        "$exe" --render "$out/example.json" "$out/Example.png"
        rmdir "$out/assets/icons"
        chmod 644 "$out/Example.png"
        archive="$name-macOS-$(uname -m).zip"
        ditto -c -k --keepParent "$out" "$stage/$archive"
        ;;
    *) echo 'Run this script on Linux or macOS.' >&2; exit 1 ;;
esac
cp "$stage/$archive" "dist/$archive"
echo "Created dist/$archive"
