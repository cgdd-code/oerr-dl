#!/usr/bin/env bash
# Minimaler Ersatz für pkg-config beim ffmpeg-Bau: kennt nur die selbst gebauten Bibliotheken unter
# $OERR_DEPS (SVT-AV1, Opus, unter Windows die NVENC-Header). Wird von build-ffmpeg-*.sh benutzt.
set -euo pipefail
want=""
mode=exists
for a in "$@"; do
  case "$a" in
    --version) echo 0.29; exit 0 ;;
    --cflags) mode=cflags ;;
    --libs) mode=libs ;;
    --modversion) mode=version ;;
    -*) ;;
    SvtAv1Enc* | opus* | ffnvcodec*) want="${a%% *}" ;;
  esac
done
[[ -n "$want" ]] || exit 1
pc="$OERR_DEPS/lib/pkgconfig/$want.pc"
[[ -f "$pc" ]] || exit 1
case "$mode" in
  version) sed -n 's/^Version: *//p' "$pc" ;;
  cflags)
    case "$want" in
      opus) echo "-I$OERR_DEPS/include/opus" ;;
      ffnvcodec) echo "-I$OERR_DEPS/include" ;;
      *) echo "-I$OERR_DEPS/include/svt-av1" ;;
    esac ;;
  libs)
    case "$want" in
      opus) echo "-L$OERR_DEPS/lib -lopus -lm" ;;
      ffnvcodec) ;;
      *) echo "-L$OERR_DEPS/lib -lSvtAv1Enc -lpthread -lm" ;;
    esac ;;
esac
