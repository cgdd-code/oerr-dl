#!/usr/bin/env bash
# Baut das minimale ffmpeg (LGPL-2.1+) für Windows x64: HLS lesen, MP4/MKV schreiben und nach AV1 (CPU: SVT-AV1;
# GPU: AMD AMF, NVIDIA NVENC, Media Foundation) und Opus umcodieren. Idempotent.
# Läuft in der CI unter MSYS2 (CLANG64) und zum Testen auf macOS/Linux mit llvm-mingw im PATH.
# Benötigt: clang mit Ziel x86_64-w64-mingw32, llvm-ar/-nm/-ranlib/-strip/-windres, cmake, make, nasm, curl.
# Ergebnis: src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe
set -euo pipefail
cd "$(dirname "$0")/.."

# Versionen wie in build-ffmpeg-macos.sh; beide Skripte gemeinsam ändern.
VERSION=9.1
SHA256=1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
SVT_VERSION=4.3.0
SVT_SHA256=95ce8fc2381ba707e65ac8b9b2e165915bfbe9cd4d2f7b0f58d64ce31bd98f6d
OPUS_VERSION=1.6.1
OPUS_SHA256=6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1
AMF_VERSION=1.5.3
AMF_SHA256=0f521ad98041f8001147cded4a660127f18b1c27a801a5cd691bda1fa48381be
NV_VERSION=13.0.19.0
NV_SHA256=13da39edb3a40ed9713ae390ca89faa2f1202c9dda869ef306a8d4383e242bee

ROOT="$PWD"
OUT="$ROOT/src-tauri/binaries"
WORK="$ROOT/target/ffmpeg-windows"
EXE="$OUT/ffmpeg-x86_64-pc-windows-msvc.exe"
# MSYS2 kennt clang nur ohne Präfix.
CC="$(basename "$(command -v x86_64-w64-mingw32-clang || command -v clang)")"
CXX="${CC}++"
HOST_CC="$(basename "$(command -v gcc || command -v clang)")"
GENERATOR="$(command -v ninja >/dev/null && echo Ninja || echo "Unix Makefiles")"
# llvm-windres allein findet unter macOS/Linux die Windows-Header nicht.
WINDRES="$(command -v x86_64-w64-mingw32-windres || command -v llvm-windres)"
JOBS="$(getconf _NPROCESSORS_ONLN 2>/dev/null || nproc)"
sha() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }

STAMP="$(cat scripts/build-ffmpeg-windows.sh scripts/ffmpeg-pkg-config.sh | sha | cut -d' ' -f1)"
if [[ -f "$EXE" && "$(cat "$OUT/.stamp-windows" 2>/dev/null)" == "$STAMP" ]]; then
  echo "ffmpeg $VERSION für Windows ist aktuell."
  exit 0
fi

mkdir -p "$WORK" "$OUT"
fetch() { # Datei, URL, SHA-256
  echo "$3  $WORK/$1" | sha -c - >/dev/null 2>&1 && return
  curl -fL --retry 3 -o "$WORK/$1" "$2"
  echo "$3  $WORK/$1" | sha -c - >/dev/null || { echo "Prüfsumme von $1 stimmt nicht." >&2; exit 1; }
}
fetch ffmpeg.tar.xz "https://ffmpeg.org/releases/ffmpeg-$VERSION.tar.xz" "$SHA256"
fetch svt.tar.gz "https://gitlab.com/AOMediaCodec/SVT-AV1/-/archive/v$SVT_VERSION/SVT-AV1-v$SVT_VERSION.tar.gz" "$SVT_SHA256"
fetch opus.tar.gz "https://downloads.xiph.org/releases/opus/opus-$OPUS_VERSION.tar.gz" "$OPUS_SHA256"
fetch amf.tar.gz "https://github.com/GPUOpen-LibrariesAndSDKs/AMF/releases/download/v$AMF_VERSION/AMF-headers-v$AMF_VERSION.tar.gz" "$AMF_SHA256"
fetch nv.tar.gz "https://github.com/FFmpeg/nv-codec-headers/releases/download/n$NV_VERSION/nv-codec-headers-$NV_VERSION.tar.gz" "$NV_SHA256"

export OERR_DEPS="$WORK/deps"
unpack() { # Name
  rm -rf "${WORK:?}/$1" && mkdir -p "$WORK/$1/src"
  tar -xf "$WORK/$1".tar.* -C "$WORK/$1/src" --strip-components 1
}
build_dep() { # Name, Version (für den Stempel), cmake-Optionen …
  local name=$1 stamp
  stamp="$*"
  [[ "$(cat "$OERR_DEPS/.stamp-$name" 2>/dev/null)" == "$stamp" ]] && return
  shift 2
  unpack "$name"
  { cmake -G "$GENERATOR" -S "$WORK/$name/src" -B "$WORK/$name/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
    -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 \
    -DCMAKE_C_COMPILER="$CC" -DCMAKE_CXX_COMPILER="$CXX" \
    -DCMAKE_RC_COMPILER="$WINDRES" -DCMAKE_INSTALL_PREFIX="$OERR_DEPS" -DCMAKE_INSTALL_LIBDIR=lib "$@" &&
    cmake --build "$WORK/$name/build" -j "$JOBS" --target install; } >"$WORK/$name.log" 2>&1 \
    || { tail -30 "$WORK/$name.log" >&2; exit 1; }
  echo "$stamp" >"$OERR_DEPS/.stamp-$name"
}
build_dep svt "$SVT_VERSION" -DBUILD_APPS=OFF -DBUILD_TESTING=OFF
build_dep opus "$OPUS_VERSION" -DOPUS_BUILD_PROGRAMS=OFF -DOPUS_BUILD_TESTING=OFF

# AMF und NVENC bestehen nur aus Headern; die Bibliotheken bringt der Grafiktreiber mit.
unpack amf
rm -rf "$OERR_DEPS/include/AMF" "$OERR_DEPS/include/ffnvcodec"
cp -R "$WORK/amf/src/AMF" "$OERR_DEPS/include/AMF"
unpack nv
cp -R "$WORK/nv/src/include/ffnvcodec" "$OERR_DEPS/include/ffnvcodec"
printf 'Name: ffnvcodec\nVersion: %s\n' "$NV_VERSION" >"$OERR_DEPS/lib/pkgconfig/ffnvcodec.pc"

unpack ffmpeg
cd "$WORK/ffmpeg/src"
# Ohne --enable-gpl/--enable-nonfree; TLS über das System (SChannel). mp3_mf wird nicht benutzt: Im Makefile von
# ffmpeg 9.1 fehlt mfenc.o für av1_mf, erst ein weiterer Media-Foundation-Encoder bringt die Datei mit.
./configure \
  --arch=x86_64 --target-os=mingw32 --enable-cross-compile \
  --cc="$CC" --cxx="$CXX" --host-cc="$HOST_CC" \
  --ar=llvm-ar --nm=llvm-nm --ranlib=llvm-ranlib --strip=llvm-strip --windres="$WINDRES" \
  --extra-cflags="-I$OERR_DEPS/include" --extra-ldflags="-static" \
  --disable-everything --disable-autodetect --disable-doc --disable-debug \
  --disable-ffplay --disable-ffprobe --disable-avdevice \
  --pkg-config="$ROOT/scripts/ffmpeg-pkg-config.sh" --pkg-config-flags=--static \
  --enable-libsvtav1 --enable-libopus --enable-amf --enable-ffnvcodec --enable-nvenc --enable-mediafoundation \
  --enable-d3d11va --enable-schannel \
  --enable-protocol=file,pipe,http,https,tls,tcp,crypto \
  --enable-demuxer=hls,mov,mpegts,aac,matroska,rawvideo,ffmetadata,srt,webvtt,image_jpeg_pipe,image_png_pipe \
  --enable-muxer=mp4,matroska,null \
  --enable-parser=h264,hevc,aac,opus,av1,mjpeg,png \
  --enable-decoder=h264,hevc,aac,opus,rawvideo,mjpeg,png,subrip,webvtt \
  --enable-encoder=libsvtav1,av1_amf,av1_nvenc,av1_mf,mp3_mf,libopus,wrapped_avframe,subrip,movtext \
  --enable-filter=scale,format,aformat,aresample \
  --enable-bsf=aac_adtstoasc,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata \
  || { grep ERROR ffbuild/config.log >&2; tail -5 ffbuild/config.log >&2; exit 1; }
make -j"$JOBS" ffmpeg.exe >"$WORK/ffmpeg.log" 2>&1 || { grep -E 'error|undefined' "$WORK/ffmpeg.log" | head -30 >&2; exit 1; }
llvm-strip ffmpeg.exe

{
  cat COPYING.LGPLv2.1
  for part in svt/src/LICENSE.md svt/src/PATENTS.md opus/src/COPYING; do
    printf '\n\n===== %s =====\n\n' "$part"
    cat "$WORK/$part"
  done
  # Die Header von AMF und NVENC tragen ihre MIT-Lizenz im Dateikopf.
  printf '\n\n===== AMF (MIT) =====\n\n'
  sed -n '/^\/\/ *MIT license/,/^$/p' "$OERR_DEPS/include/AMF/core/Factory.h"
  printf '\n\n===== nv-codec-headers (MIT) =====\n\n'
  sed '/\*\//q' "$OERR_DEPS/include/ffnvcodec/nvEncodeAPI.h"
} >"$OUT/ffmpeg-LICENSE-windows.txt"
cp ffmpeg.exe "$EXE"
echo "$STAMP" >"$OUT/.stamp-windows"
ls -lh "$EXE"
