#!/bin/bash
set -euo pipefail

usage() {
    echo "usage: package.sh [--out-dir <dir>] [--telemetry-endpoint <url>] [--ffmpeg <file>] [--ffmpeg-license <file>] [--sign <identity>]" >&2
    exit 2
}

repository=$(cd "$(dirname "$0")/../.." && pwd)
out_dir="$repository/dist"
endpoint=""
ffmpeg=""
ffmpeg_license=""
identity="-"

while [[ $# -gt 0 ]]; do
    [[ $# -ge 2 && -n $2 ]] || usage
    case $1 in
        --out-dir) out_dir=$2 ;;
        --telemetry-endpoint) endpoint=$2 ;;
        --ffmpeg) ffmpeg=$2 ;;
        --ffmpeg-license) ffmpeg_license=$2 ;;
        --sign) identity=$2 ;;
        *) usage ;;
    esac
    shift 2
done

if [[ -n $endpoint ]]; then
    pattern='^(https://[^/]+|http://(127\.0\.0\.1|localhost)(:[0-9]+)?)/?$'
    [[ $endpoint =~ $pattern ]] || { echo "invalid telemetry endpoint: $endpoint" >&2; exit 2; }
    export ANIMEMORIA_TELEMETRY_ENDPOINT=$endpoint
fi
absolute() {
    [[ -f $1 ]] || { echo "no such file: $1" >&2; exit 2; }
    echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
}
if [[ -n $ffmpeg ]]; then ffmpeg=$(absolute "$ffmpeg"); fi
if [[ -n $ffmpeg_license ]]; then ffmpeg_license=$(absolute "$ffmpeg_license"); fi
mkdir -p "$out_dir"
out_dir=$(cd "$out_dir" && pwd)

case $(uname -m) in
    arm64) arch=arm64 target=aarch64-apple-darwin ;;
    x86_64) arch=x64 target=x86_64-apple-darwin ;;
    *) echo "unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac

cd "$repository"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~"$'\x1f'"--remap-path-prefix=$repository=."

metadata=$(cargo metadata --no-deps --locked --format-version 1)
field() { node -e "const m = JSON.parse(require('fs').readFileSync(0)); console.log($1)" <<<"$metadata"; }
version=$(field "m.packages.find((p) => p.name === 'animemoria-daemon').version")
built="$(field m.target_directory)/$target/release"
programs=(animemoria-daemon animemoria-ui animemoria-native-host)
cargo build --release --locked --target "$target" "${programs[@]/#/-p}"

staging=$(mktemp -d "$out_dir/staging.XXXXXX")
trap 'rm -rf "$staging"' EXIT
root="$staging/Animemoria"
app="$root/Animemoria.app"
mkdir -p "$app/Contents/MacOS" "$root/extension/adapters" "$root/docs"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleName</key><string>Animemoria</string>
    <key>CFBundleDisplayName</key><string>Animemoria</string>
    <key>CFBundleIdentifier</key><string>dev.animemoria.app</string>
    <key>CFBundleExecutable</key><string>animemoria-daemon</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>15.0</string>
    <key>LSUIElement</key><true/>
    <key>NSScreenCaptureUsageDescription</key><string>アニメの場面を撮影するために画面を収録します。</string>
</dict>
</plist>
PLIST

for program in "${programs[@]}"; do cp "$built/$program" "$app/Contents/MacOS/"; done
if [[ -n $ffmpeg ]]; then cp "$ffmpeg" "$app/Contents/MacOS/ffmpeg"; fi
codesign --force --deep --sign "$identity" "$app"

ln -s /Applications "$root/Applications"
cp extension/{manifest.json,background.js,content.js,report.js} "$root/extension/"
cp extension/adapters/*.js "$root/extension/adapters/"
cp LICENSE-MIT LICENSE-APACHE README.md "$root/"
if [[ -n $ffmpeg_license ]]; then cp "$ffmpeg_license" "$root/FFMPEG-LICENSE.txt"; fi
cp docs/{usage,settings,extension,development}.md "$root/docs/"
node packaging/third-party-licenses.mjs "$target" "$root/THIRD-PARTY-LICENSES.txt"

image="$out_dir/Animemoria-v$version-macos-$arch.dmg"
hdiutil create -volname Animemoria -srcfolder "$root" -ov -format UDZO "$image"
echo "$image"
