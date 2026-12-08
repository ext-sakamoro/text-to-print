#!/usr/bin/env bash
# scripts/frame_capture.sh <out-dir> — draw every tab of the desktop app at a fixed
# frame and write the frames as PNG, twice, and fail unless both runs give the
# same bytes
#
# The frames come from the real app (crates/app/src/frame_capture.rs drives
# `App` with egui_kittest and draws it offscreen through wgpu) Use it to compare
# two commits: run it on each and compare the frames (sha256, then
# image_color_diff for the pixels that differ)
#
# What is held fixed, and why each one would otherwise move the pixels:
#   - window: 1200 x 800 points (the shipped size), 2.0 pixels per point (not the screen's scale)
#   - time:   8 frames per tab at a fixed 0.25 s step (egui's clock, not the wall clock);
#             a fresh database, so tier Free, usage 0 and an empty history (nothing dated is drawn);
#             wall-clock reads in the app are only made while generating, which the capture never starts
#   - language: APP_LANG=en (the app otherwise follows the machine's locale), TEXT_TO_PRINT_LANG unset
#   - theme:  dark (not the system's)
#   - fonts:  the embedded NotoSansJP plus egui's own (no system font is read); a glyph none of them has is drawn as a box, as in the shipped app
#   - random ids: the signing seed (identity.key) and profile_id are written before the app opens
#   - paths:  the data directory is one fixed path ($T2P_CAPTURE_DATA, default below), emptied before each run;
#             Settings can show it, so it must not depend on <out-dir>
#   - network and downloads: off (Startup::CAPTURE, test builds only): no update check, no model
#             download and so no sidecar, no preset sync (the bundled presets are drawn), no gallery
#             fetch and no share-queue sweep; a server's answer would otherwise change the frames, and
#             two runs minutes apart would match each other but not a run on another day
#   - renderer: egui-wgpu's predictable options; the frames are only comparable on the same machine and driver
#
# Output: <out-dir>/run1/*.png and <out-dir>/run2/*.png, plus <out-dir>/SHA256SUMS of run1
# Exit 1 when a run writes no frame, the two runs write different files or any frame differs by a byte
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <out-dir>" >&2
  exit 2
fi
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$1"
out=$(cd "$1" && pwd)
data=${T2P_CAPTURE_DATA:-${TMPDIR:-/tmp}/text-to-print-frame-capture-data}
data=${data%/}
export T2P_CAPTURE_DATA=$data APP_LANG=en
unset TEXT_TO_PRINT_LANG

for run in 1 2; do
  rm -rf "$data" "$out/work" "$out/run$run"
  mkdir -p "$out/work"
  (cd "$root" && T2P_CAPTURE_DIR="$out/work" cargo test --locked -p text-to-print --bin text-to-print \
    -- --ignored --exact frame_capture::capture_every_tab --nocapture)
  mv "$out/work" "$out/run$run"
  rm -rf "$data"
done

n1=$(find "$out/run1" -name '*.png' | wc -l | tr -d ' ')
n2=$(find "$out/run2" -name '*.png' | wc -l | tr -d ' ')
if [ "$n1" -eq 0 ]; then
  echo "frame_capture: no frame written (0 compared)" >&2
  exit 1
fi
if [ "$n1" -ne "$n2" ]; then
  echo "frame_capture: run 1 wrote $n1 frames, run 2 wrote $n2" >&2
  exit 1
fi

fail=0
compared=0
for f in "$out"/run1/*.png; do
  name=$(basename "$f")
  if [ ! -f "$out/run2/$name" ]; then
    echo "frame_capture: $name is missing from run 2" >&2
    fail=1
    continue
  fi
  if cmp -s "$f" "$out/run2/$name"; then
    compared=$((compared + 1))
  else
    echo "frame_capture: $name differs between the two runs" >&2
    fail=1
  fi
done
(cd "$out/run1" && shasum -a 256 ./*.png) > "$out/SHA256SUMS"
cat "$out/SHA256SUMS"
if [ "$fail" -ne 0 ] || [ "$compared" -eq 0 ]; then
  echo "frame_capture: FAIL ($compared of $n1 frames identical across 2 runs)" >&2
  exit 1
fi
echo "frame_capture: $compared of $n1 frames identical across 2 runs"
