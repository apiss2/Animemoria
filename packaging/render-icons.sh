#!/bin/bash
set -euo pipefail

for tool in rsvg-convert iconutil sips node; do
    command -v "$tool" >/dev/null || { echo "$tool is required" >&2; exit 1; }
done
cd "$(dirname "$0")/.."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
render() { rsvg-convert --width "$2" --height "$3" --output "$4" "$1"; }

iconset="$work/AppIcon.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    render assets/icon-macos.svg "$size" "$size" "$iconset/icon_${size}x${size}.png"
    render assets/icon-macos.svg $((size * 2)) $((size * 2)) "$iconset/icon_${size}x${size}@2x.png"
done
iconutil --convert icns --output assets/AppIcon.icns "$iconset"

sizes=(16 24 32 48 64 128 256)
for size in "${sizes[@]}"; do render assets/icon-windows.svg "$size" "$size" "$work/$size.png"; done
node - assets/animemoria.ico "$work" "${sizes[@]}" <<'JS'
const { readFileSync, writeFileSync } = require("node:fs");
const [output, work, ...sizes] = process.argv.slice(2);
const images = sizes.map((size) => readFileSync(`${work}/${size}.png`));
const header = Buffer.alloc(6 + 16 * images.length);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(images.length, 4);
let offset = header.length;
images.forEach((image, index) => {
  const entry = 6 + 16 * index;
  header.writeUInt8(Number(sizes[index]) % 256, entry);
  header.writeUInt8(Number(sizes[index]) % 256, entry + 1);
  header.writeUInt16LE(1, entry + 4);
  header.writeUInt16LE(32, entry + 6);
  header.writeUInt32LE(image.length, entry + 8);
  header.writeUInt32LE(offset, entry + 12);
  offset += image.length;
});
writeFileSync(output, Buffer.concat([header, ...images]));
JS

render assets/tray-macos.svg 36 36 assets/tray-macos.png
render assets/tray-windows.svg 32 32 assets/tray-windows.png
mkdir -p extension/icons
for size in 16 32 48 128; do render assets/icon-windows.svg "$size" "$size" "extension/icons/icon-$size.png"; done
render packaging/macos/dmg-background.svg 1120 680 packaging/macos/dmg-background.png
sips --setProperty dpiWidth 144 --setProperty dpiHeight 144 packaging/macos/dmg-background.png >/dev/null
