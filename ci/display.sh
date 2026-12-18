#!/bin/sh
# Run from the repository root on an isolated Linux runner.
set -eu
display=${1:?expected wayland or x11}
probe="$PWD/experiments/t02-wgpu/target/debug/gpu"
set -- /usr/share/vulkan/icd.d/lvp_icd*.json
test -f "$1" || { echo "Mesa lavapipe missing" >&2; exit 1; }
export VK_ICD_FILENAMES="$1"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
dir=$(mktemp -d)
export XDG_RUNTIME_DIR="$dir"
cleanup() {
    if [ -n "${server:-}" ]; then
        kill "$server" 2>/dev/null || :
        wait "$server" || :
    fi
    rm -rf "$dir"
}
trap cleanup EXIT
cd "$dir"
case "$display" in
    wayland)
        export WAYLAND_DISPLAY=wayland-ci
        socket="$dir/$WAYLAND_DISPLAY"
        case "$(weston --version)" in
            "weston 10."*) renderer=--use-pixman ;;
            *) renderer=--renderer=pixman ;;
        esac
        weston --no-config --backend=headless-backend.so "$renderer" --shell=kiosk-shell.so \
            --socket="$WAYLAND_DISPLAY" --width=256 --height=192 --idle-time=0 &
        ;;
    x11)
        export DISPLAY=:91
        socket=/tmp/.X11-unix/X91
        test ! -e "$socket" || { echo "Display $DISPLAY busy" >&2; exit 1; }
        Xvfb "$DISPLAY" -screen 0 640x480x24 -nolisten tcp &
        ;;
    *) echo "Expected wayland or x11" >&2; exit 2 ;;
esac
server=$!
attempt=0
until [ -S "$socket" ]; do
    kill -0 "$server"
    attempt=$((attempt + 1))
    [ "$attempt" -le 20 ] || { echo "No socket for $display" >&2; exit 1; }
    sleep 1
done

timeout 60 "$probe" vk >result.json || { cat result.json; exit 1; }
cat result.json
grep -Fq "\"display\":\"$display\"" result.json
grep -Fq '"backend":"Vulkan"' result.json
grep -Fq '"ok":true' result.json
test -s gpu.ppm
sha256sum gpu.ppm
