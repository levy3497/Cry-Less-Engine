#!/bin/sh
# Run inside an isolated display namespace; requires Weston or Xvfb and lavapipe.
set -eu
display=${1:?expected wayland or x11}
output=${2:?expected an empty output directory}
case "$output" in /*) ;; *) echo 'Output directory must be absolute' >&2; exit 2;; esac
mkdir -p "$output"
test -z "$(ls -A "$output")" || { echo 'Output directory must be empty' >&2; exit 2; }
repo=$PWD
runtime=$(mktemp -d)
server=
cleanup() {
    status=$?
    trap - EXIT
    if [ -n "$server" ]; then kill "$server" 2>/dev/null || :; wait "$server" 2>/dev/null || :; fi
    rm -rf "$runtime"
    exit "$status"
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
set -- /usr/share/vulkan/icd.d/lvp_icd*.json
test -f "$1"
export VK_ICD_FILENAMES="$1" XDG_RUNTIME_DIR="$runtime"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
case "$display" in
    wayland)
        export WAYLAND_DISPLAY=wayland-nightly
        socket="$runtime/$WAYLAND_DISPLAY"
        case "$(weston --version)" in "weston 10."*) renderer=--use-pixman;; *) renderer=--renderer=pixman;; esac
        weston --no-config --backend=headless-backend.so "$renderer" --shell=desktop-shell.so \
            --socket="$WAYLAND_DISPLAY" --width=768 --height=512 --idle-time=0 >"$output/server.log" 2>&1 &
        ;;
    x11)
        export DISPLAY=:91
        socket=/tmp/.X11-unix/X91
        test ! -e "$socket" || { echo 'Display :91 busy' >&2; exit 1; }
        Xvfb "$DISPLAY" -screen 0 1024x768x24 -nolisten tcp >"$output/server.log" 2>&1 &
        ;;
    *) echo 'Expected wayland or x11' >&2; exit 2;;
esac
server=$!
attempt=0
until [ -S "$socket" ]; do
    kill -0 "$server" 2>/dev/null || { echo 'Display exited' >&2; exit 1; }
    attempt=$((attempt + 1)); [ "$attempt" -le 20 ] || { echo 'Display timeout' >&2; exit 1; }
    sleep 1
done
cd "$output"
for mode in second surface-second direct; do
    if [ "$mode" = second ]; then unset CRYLESS_CAPTURE_MODE; else export CRYLESS_CAPTURE_MODE="$mode"; fi
    CRYLESS_STAGE_PROFILE=1 timeout 60 "$repo/target/debug/cryless" scene --backend vulkan --frames 3 \
        --capture "$mode.ppm" >"$mode.json" 2>"$mode.log"
done
python3 -I - "$display" <<'PY'
import json, pathlib, sys
root = pathlib.Path('.')
images = []
configs = {}
for mode in ('second', 'surface-second', 'direct'):
    report = json.loads((root / f'{mode}.json').read_text())
    assert report['ok'] and report['data']['display'] == sys.argv[1]
    assert report['data']['backend'] == 'Vulkan' and report['data']['device_type'] == 'Cpu'
    records = [json.loads(line) for line in (root / f'{mode}.log').read_text().splitlines() if line.startswith('{')]
    captures = [row for row in records if row.get('capture_mode') is not None]
    assert len(captures) == 1, (mode, captures)
    row = captures[0]
    assert row['frame'] == 3 and row['dropped_before'] == 0
    configured = row['surface_copy_src']
    assert type(configured) is bool
    configs[mode] = configured
    expected = 'direct' if mode == 'direct' and configured else 'second'
    assert row['capture_mode'] == expected and row['passes'] == (1 if expected == 'direct' else 2)
    if mode == 'second': assert not configured
    image = (root / f'{mode}.ppm').read_bytes()
    assert image.startswith(b'P6\n768 512\n255\n') and len(image) == 1179663
    images.append(image)
    print(mode, 'effective=' + expected, 'surface_copy_src=' + str(configured))
assert images[0] == images[1] == images[2], 'PPM images differ between modes'
assert configs['direct'] == configs['surface-second'], 'inconsistent surface usage between requested modes'
print('PPM images match')
PY
