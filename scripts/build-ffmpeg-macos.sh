#!/usr/bin/env bash
# Baut ein minimales ffmpeg (LGPL-2.1+) aus dem offiziellen Quellcode: HLS lesen, MP4/MKV schreiben und
# nach AV1 (SVT-AV1), H.265 (VideoToolbox) und Opus umcodieren.
# Ergebnis: src-tauri/binaries/ffmpeg-aarch64-apple-darwin. Idempotent.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=9.1
SHA256=1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
URL="https://ffmpeg.org/releases/ffmpeg-$VERSION.tar.xz"
SVT_VERSION=4.3.0
SVT_SHA256=95ce8fc2381ba707e65ac8b9b2e165915bfbe9cd4d2f7b0f58d64ce31bd98f6d
SVT_URL="https://gitlab.com/AOMediaCodec/SVT-AV1/-/archive/v$SVT_VERSION/SVT-AV1-v$SVT_VERSION.tar.gz"
OPUS_VERSION=1.6.1
OPUS_SHA256=6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1
OPUS_URL="https://downloads.xiph.org/releases/opus/opus-$OPUS_VERSION.tar.gz"
ROOT="$PWD"
OUT="$ROOT/src-tauri/binaries"
WORK="$ROOT/target/ffmpeg"

[[ "$(uname -sm)" == "Darwin arm64" ]] || { echo "Nur für macOS auf Apple Silicon." >&2; exit 1; }

# Ändern sich Version oder Skript, wird neu gebaut.
STAMP="$(cat scripts/build-ffmpeg-macos.sh scripts/ffmpeg-pkg-config.sh | shasum -a 256 | cut -d' ' -f1)"
if [[ -x "$OUT/ffmpeg-aarch64-apple-darwin" && "$(cat "$OUT/.stamp" 2>/dev/null)" == "$STAMP" ]]; then
  echo "ffmpeg $VERSION ist aktuell."
  exit 0
fi

mkdir -p "$WORK" "$OUT"
fetch() { # Datei, URL, SHA-256
  local ok='shasum -a 256 -c -'
  echo "$3  $1" | $ok >/dev/null 2>&1 && return
  curl -fL --retry 3 -o "$1" "$2"
  echo "$3  $1" | $ok >/dev/null || { echo "Prüfsumme von $1 stimmt nicht." >&2; exit 1; }
}
archive="$WORK/ffmpeg-$VERSION.tar.xz"
fetch "$archive" "$URL" "$SHA256"
fetch "$WORK/svt-av1-$SVT_VERSION.tar.gz" "$SVT_URL" "$SVT_SHA256"
fetch "$WORK/opus-$OPUS_VERSION.tar.gz" "$OPUS_URL" "$OPUS_SHA256"

# cmake nur für den Bau, notfalls in einer eigenen Python-Umgebung unter target/.
if ! command -v cmake >/dev/null; then
  [[ -x "$WORK/venv/bin/cmake" ]] || { python3 -m venv "$WORK/venv" && "$WORK/venv/bin/pip" -q install cmake==4.*; }
  export PATH="$WORK/venv/bin:$PATH"
fi
# Keine Pfade dieses Rechners in die Programmdatei schreiben.
export CFLAGS="-ffile-prefix-map=$ROOT=." CXXFLAGS="-ffile-prefix-map=$ROOT=."
export PATH="$ROOT/scripts:$PATH"
export OERR_DEPS="$WORK/deps"
rm -rf "$OERR_DEPS"
build_dep() { # Name, Archiv, cmake-Optionen …
  local name=$1 tar=$2
  shift 2
  rm -rf "$WORK/$name" && mkdir -p "$WORK/$name/src"
  tar -xf "$tar" -C "$WORK/$name/src" --strip-components 1
  cmake -S "$WORK/$name/src" -B "$WORK/$name/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
    -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0 -DCMAKE_INSTALL_PREFIX="$OERR_DEPS" \
    -DCMAKE_INSTALL_LIBDIR=lib "$@" >"$WORK/$name.log" 2>&1
  cmake --build "$WORK/$name/build" -j "$(sysctl -n hw.ncpu)" --target install >>"$WORK/$name.log" 2>&1 \
    || { tail -20 "$WORK/$name.log" >&2; exit 1; }
}
build_dep svt "$WORK/svt-av1-$SVT_VERSION.tar.gz" -DBUILD_APPS=OFF -DBUILD_TESTING=OFF
build_dep opus "$WORK/opus-$OPUS_VERSION.tar.gz" -DOPUS_BUILD_PROGRAMS=OFF -DOPUS_BUILD_TESTING=OFF

src="$WORK/ffmpeg-$VERSION"
rm -rf "$src"
tar -xf "$archive" -C "$WORK"
cd "$src"
# Ohne --enable-gpl/--enable-nonfree; TLS über das System (SecureTransport).
./configure \
  --arch=arm64 --cc=clang \
  --extra-cflags="-mmacosx-version-min=11.0" --extra-ldflags="-mmacosx-version-min=11.0" \
  --disable-everything --disable-autodetect --disable-doc --disable-debug \
  --disable-ffplay --disable-ffprobe --disable-avdevice \
  --pkg-config=ffmpeg-pkg-config.sh --pkg-config-flags=--static \
  --enable-libsvtav1 --enable-libopus --enable-videotoolbox \
  --enable-securetransport \
  --enable-protocol=file,pipe,http,https,tls,tcp,crypto \
  --enable-demuxer=hls,mov,mpegts,aac,matroska,rawvideo,ffmetadata,srt,webvtt,image_jpeg_pipe,image_png_pipe \
  --enable-muxer=mp4,matroska,null \
  --enable-parser=h264,hevc,aac,opus,av1,mjpeg,png \
  --enable-decoder=h264,hevc,aac,opus,rawvideo,mjpeg,png,subrip,webvtt \
  --enable-encoder=libsvtav1,hevc_videotoolbox,libopus,wrapped_avframe,subrip,movtext \
  --enable-filter=scale,format,aformat,aresample \
  --enable-bsf=aac_adtstoasc,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata
make -j"$(sysctl -n hw.ncpu)" ffmpeg
strip ffmpeg
codesign --force --sign - ffmpeg

{
  cat COPYING.LGPLv2.1
  for part in svt/src/LICENSE.md svt/src/PATENTS.md opus/src/COPYING; do
    printf '\n\n===== %s =====\n\n' "$part"
    cat "$WORK/$part"
  done
} >"$OUT/ffmpeg-LICENSE.txt"
cp ffmpeg "$OUT/ffmpeg-aarch64-apple-darwin"
echo "$STAMP" > "$OUT/.stamp"
cd "$ROOT"
rm -rf "$src"
"$OUT/ffmpeg-aarch64-apple-darwin" -hide_banner -L | head -8
ls -lh "$OUT/ffmpeg-aarch64-apple-darwin"
