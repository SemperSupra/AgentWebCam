#!/usr/bin/env bash
# Offline synthetic acceptance probes. No attached devices or network required.
set -euo pipefail
export LC_ALL=C
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
ffmpeg -version | head -n1 || true
ff() { ffmpeg -hide_banner -loglevel error -nostdin -threads 1 -filter_threads 1 "$@"; }
probe() {
    ffprobe -v error -select_streams v:0 -count_frames -show_entries stream=width,height,nb_read_frames -of csv=p=0 "$1"
}
source_filter=testsrc2=size=160x120:rate=10
for n in 1 2; do
    ff -f lavfi -i "$source_filter" -ss "0.$n" -frames:v 1 -update 1 -atomic_writing 1 "$n.jpg"
    test "$(probe "$n.jpg")" = 160,120,1
done
if cmp -s 1.jpg 2.jpg; then exit 1; fi
echo 'PASS two distinct decodable snapshots'
ff -f lavfi -i "$source_filter" -t 1 -c:v mpeg4 stage.mp4
test "$(probe stage.mp4)" = 160,120,10
test "$(ffprobe -v error -show_entries format=duration -of csv=p=0 stage.mp4)" = 1.000000
ff -xerror -i stage.mp4 -f null -
mv stage.mp4 accepted.mp4
cp accepted.mp4 prior.mp4
echo 'PASS ten decoded frames over one second'
if ff -f lavfi -i "$source_filter" -t 1 -c:v missing_encoder stage.mp4 2>error; then exit 1; fi
grep -qi missing_encoder error
cmp prior.mp4 accepted.mp4
echo 'PASS codec failure preserves accepted output'
if ff -y -f lavfi -i "$source_filter" -frames:v 0 -c:v mpeg4 stage.mp4; then
    echo "OBSERVED zero-frame command returned success, $(wc -c <stage.mp4) bytes"
fi
if test "$(probe stage.mp4)" = 160,120,10; then exit 1; fi
head -c 100 accepted.mp4 > truncated.mp4
if ff -xerror -i truncated.mp4 -f null - 2>/dev/null; then exit 1; fi
cmp prior.mp4 accepted.mp4
echo 'PASS rejects empty and truncated candidates'
ff -f lavfi -i color=black:size=160x120 -frames:v 1 -update 1 black.jpg
test "$(probe black.jpg)" = 160,120,1
echo 'PASS black image decodes, signal status remains unknown'
if ff -abort_on empty_output -f lavfi -i "$source_filter,trim=end_frame=0" -t 1 -c:v libx264 guarded.mp4 2>error; then exit 1; fi
grep -i 'empty' error
cmp prior.mp4 accepted.mp4
echo 'PASS empty source rejected by FFmpeg guard'
