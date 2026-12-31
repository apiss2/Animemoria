#!/bin/bash
set -euo pipefail

version=8.1.4
checksum=8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
url="https://ffmpeg.org/releases/ffmpeg-$version.tar.xz"

repository=$(cd "$(dirname "$0")/../.." && pwd)
out_dir="$repository/dist/ffmpeg"
if [[ $# -eq 2 && $1 == --out-dir && -n $2 ]]; then
    out_dir=$2
elif [[ $# -ne 0 ]]; then
    echo "usage: build-ffmpeg.sh [--out-dir <dir>]" >&2
    exit 2
fi
mkdir -p "$out_dir"
out_dir=$(cd "$out_dir" && pwd)

work="$repository/target/ffmpeg"
archive="$work/download/ffmpeg-$version.tar.xz"
mkdir -p "$work/download"
[[ -f $archive ]] || curl -fsSL -o "$archive" "$url"
echo "$checksum  $archive" | shasum -a 256 -c -

source_dir="$work/ffmpeg-$version"
rm -rf "${source_dir:?}"
tar -xf "$archive" -C "$work"

join() { local IFS=,; echo "$*"; }
encoders=(h264_videotoolbox aac gif rawvideo wrapped_avframe pcm_s16le)
decoders=(h264 hevc vp9 aac opus pcm_s16le pcm_s24le pcm_s32le pcm_f32le gif png mjpeg rawvideo wrapped_avframe)
demuxers=(mov matroska gif image2 image_png_pipe image_jpeg_pipe concat aac)
muxers=(mp4 mov gif rawvideo null)
parsers=(h264 hevc vp9 aac opus png mjpeg gif)
filters=(scale crop setparams setsar showinfo split palettegen paletteuse concat format aformat fps aresample
    null anull color copy trim atrim setpts asetpts transpose hflip vflip rotate)
bitstream_filters=(h264_metadata h264_mp4toannexb hevc_mp4toannexb aac_adtstoasc extract_extradata
    vp9_superframe vp9_superframe_split)
options=(
    --disable-gpl --disable-nonfree --disable-version3
    --disable-autodetect --disable-everything --disable-network --disable-doc --disable-debug
    --disable-shared --enable-static --disable-ffplay --disable-ffprobe
    --enable-videotoolbox --enable-audiotoolbox --enable-zlib
    "--enable-encoder=$(join "${encoders[@]}")"
    "--enable-decoder=$(join "${decoders[@]}")"
    "--enable-demuxer=$(join "${demuxers[@]}")"
    "--enable-muxer=$(join "${muxers[@]}")"
    "--enable-parser=$(join "${parsers[@]}")"
    "--enable-filter=$(join "${filters[@]}")"
    "--enable-bsf=$(join "${bitstream_filters[@]}")"
    --enable-protocol=file,pipe
    --enable-indev=lavfi
    --extra-cflags=-mmacosx-version-min=15.0
    --extra-ldflags=-mmacosx-version-min=15.0
)

(
    cd "$source_dir"
    ./configure "${options[@]}"
    make -j"$(sysctl -n hw.ncpu)" ffmpeg
)

external=$(otool -L "$source_dir/ffmpeg" | tail -n +2 | awk '{print $1}' | grep -v -E '^(/usr/lib/|/System/Library/)' || true)
[[ -z $external ]] || { echo "ffmpeg depends on libraries outside macOS: $external" >&2; exit 1; }

cp "$source_dir/ffmpeg" "$out_dir/ffmpeg"
{
    echo "The bundled ffmpeg is FFmpeg $version, licensed under the GNU LGPL version 2.1 or later."
    echo "Source: $url"
    echo "SHA-256: $checksum"
    echo "Configured with: ./configure ${options[*]}"
    echo
    cat "$source_dir/COPYING.LGPLv2.1"
} > "$out_dir/FFMPEG-LICENSE.txt"
echo "$out_dir/ffmpeg"
