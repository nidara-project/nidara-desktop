#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Offline motion studies only. All intermediate files live in a private directory.
set -euo pipefail

src=$(cd -- "$(dirname -- "$0")" && pwd)
root=$(cd "$src/../../.." && pwd)
brand="$root/assets/brand"
out="$root/target/brand-motion"
mkdir -p "$out"
work=$(mktemp -d "$out/.render.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
export TMPDIR="$work"
export OMP_NUM_THREADS="${OMP_NUM_THREADS:-3}"
ff=(ffmpeg -nostdin -loglevel error -y)
raw=(-f rawvideo -s 1920x1080 -framerate 60 -pix_fmt rgb24 -i -)

compile() {
    if [[ ! -x "./$1" ]]; then
        g++ -std=c++17 -O3 -ffast-math -fopenmp "$src/$1.cpp" -o "$1"
    fi
}

glass() {
    local scene=$1 logo=$2 sound=$3 title=$4
    compile "$scene"
    "./$scene" "$logo" | "${ff[@]}" "${raw[@]}" \
        -vf 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p' \
        -color_primaries:v bt709 -color_trc:v bt709 -colorspace:v bt709 \
        -x264-params colorprim=bt709:transfer=bt709:colormatrix=bt709 \
        -threads 3 -c:v libx264 -preset fast -crf 15 silent.mp4
    node "$src/$sound.cjs" | "${ff[@]}" -i silent.mp4 -f s16le -ar 48000 -ac 2 -i - \
        -map 0:v -map 1:a -c:v copy -c:a aac -b:a 192k -movflags +faststart \
        -metadata title="Nidara · $title" "Nidara-$title.mp4"
    mv "Nidara-$title.mp4" "$out/"
}

boot() {
    compile gota
    # Match the resting frame of the static watermark in nidara-system 11.
    sed 's/currentColor/white/g' "$brand/nidara-symbolic.svg" |
        rsvg-convert -w 192 -h 192 > watermark.png
    ./gota "$brand/nidara-logo.svg" boot | "${ff[@]}" "${raw[@]}" -i watermark.png \
        -filter_complex "[1:v]format=rgba,pad=1920:1080:864:249:color=black[still];[0:v]format=rgb24[base];[base][still]overlay=0:0:format=rgb:enable='gte(n,110)',format=yuv420p" \
        -threads 2 -c:v libx264 -crf 13 -movflags +faststart Gota-arranque.mp4
    mv Gota-arranque.mp4 "$out/"
}

trazo() {
    node "$src/trazo.cjs"
    for i in {0..95}; do
        rsvg-convert -b white -w 432 -h 432 "frame-$i.svg"
    done | "${ff[@]}" -framerate 60 -f image2pipe -vcodec png -i - \
        -vf 'pad=1080:1080:(ow-iw)/2:(oh-ih)/2:white,format=yuv420p' \
        -c:v libx264 -threads 2 -crf 15 -movflags +faststart Nidara-Trazo.mp4
    mv Nidara-Trazo.svg Nidara-Trazo.mp4 "$out/"
}

if (( $# == 0 )); then set -- boot trazo gota prisma; fi
for study in "$@"; do
    echo "Rendering $study in $out"
    case "$study" in
        boot) boot ;;
        trazo) trazo ;;
        gota) glass gota "$brand/nidara-logo.svg" agua Gota ;;
        prisma) glass prisma "$src/nidara-v15.svg" sonido Prisma ;;
        *) echo "Usage: bash render.sh [boot|trazo|gota|prisma] ..." >&2; exit 2 ;;
    esac
done
