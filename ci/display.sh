#!/bin/sh
# Run from the repository root on an isolated Linux runner.
# Opens a real window on Wayland or X11, drawn by software.
set -eu
display=${1:?expected wayland or x11}
set -- /usr/share/vulkan/icd.d/lvp_icd*.json
test -f "$1" || { echo "Mesa lavapipe missing" >&2; exit 1; }
export VK_ICD_FILENAMES="$1"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
dir=$(mktemp -d)
export XDG_RUNTIME_DIR="$dir"
server=
server_log=
phase=

stop_display() {
    if [ -n "$server" ]; then
        kill "$server" 2>/dev/null || :
        wait "$server" 2>/dev/null || :
        server=
    fi
}
cleanup() {
    status=$?
    trap - EXIT
    if [ "$status" -ne 0 ] && [ -n "$server_log" ]; then
        echo "Display log ($display / $phase):" >&2
        tail -n 80 "$server_log" >&2 || :
    fi
    stop_display
    rm -rf "$dir"
    exit "$status"
}
trap cleanup EXIT

check_display() {
    if ! kill -0 "$server" 2>/dev/null; then
        status=0
        wait "$server" || status=$?
        server=
        echo "$display exited during $phase (status $status)" >&2
        return 1
    fi
}

start_display() {
    phase=$1
    echo "Starting $display for $phase"
    server_log="$dir/$phase.log"
    case "$display" in
        wayland)
            export WAYLAND_DISPLAY="wayland-$phase"
            socket="$dir/$WAYLAND_DISPLAY"
            case "$(weston --version)" in
                "weston 10."*) renderer=--use-pixman ;;
                *) renderer=--renderer=pixman ;;
            esac
            weston --no-config --backend=headless-backend.so "$renderer" --shell=desktop-shell.so \
                --socket="$WAYLAND_DISPLAY" --width=768 --height=512 --idle-time=0 \
                >"$server_log" 2>&1 &
            ;;
        x11)
            export DISPLAY=:91
            socket=/tmp/.X11-unix/X91
            test ! -e "$socket" || { echo "Display $DISPLAY busy" >&2; exit 1; }
            Xvfb "$DISPLAY" -screen 0 1024x768x24 -nolisten tcp >"$server_log" 2>&1 &
            ;;
        *) echo "Expected wayland or x11" >&2; exit 2 ;;
    esac
    server=$!
    attempt=0
    until [ -S "$socket" ]; do
        check_display
        attempt=$((attempt + 1))
        [ "$attempt" -le 20 ] || { echo "No socket for $display / $phase" >&2; exit 1; }
        sleep 1
    done
    check_display
}

cargo +stable build --locked --package cryless-engine --example window
window="$PWD/target/debug/examples/window"
# Negative control: with no display server the test has to fail.
status=0
timeout 60 "$window" || status=$?
[ "$status" -eq 1 ] || { echo "Expected failure 1 without a display, got $status" >&2; exit 1; }
start_display window
timeout 60 "$window"
check_display
