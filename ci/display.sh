#!/bin/sh
# Run from the repository root on an isolated Linux runner.
# `display.sh DISPLAY` tests the old engine; `display.sh DISPLAY window` opens a
# real window with the new one and needs no build of the old.
set -eu
display=${1:?expected wayland or x11}
only=${2:-all}
case "$only" in all|window) ;; *) echo "Expected window or nothing" >&2; exit 2 ;; esac
repo="$PWD"
engine="$PWD/target/debug/cryless"
pair="$PWD/examples/scenes/pair.json"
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
if [ "$only" = all ] && [ -z "${CRYLESS_SESSION_TEST:-}" ]; then
    timeout 120 cargo +stable test --locked --bin cryless render::tests::offscreen_pixels -- --ignored --exact --nocapture
fi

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

next_phase() {
    check_display
    if [ "$display" = wayland ]; then
        # Give independent clients a fresh compositor and socket.
        stop_display
        start_display "$1"
    else
        phase=$1
    fi
}

if [ "$only" = window ]; then
    cargo +stable build --locked --workspace --exclude cryless --exclude cryless-importer --example window
    window="$repo/target/debug/examples/window"
    # Negative control: with no display server the test has to fail.
    status=0
    timeout 60 "$window" || status=$?
    [ "$status" -eq 1 ] || { echo "Expected failure 1 without a display, got $status" >&2; exit 1; }
    start_display window
    timeout 60 "$window"
    check_display
    exit 0
fi

cd "$dir"
start_display scenes

timeout 60 "$engine" scene --backend vulkan --frames 3 --capture orbit.ppm >result.json || { cat result.json; exit 1; }
cat result.json
grep -Fq "\"display\":\"$display\"" result.json
grep -Fq '"backend":"Vulkan"' result.json
grep -Fq '"ok":true' result.json
grep -Fq '"frame":3' result.json
# P6 header (15 bytes), then RGB8. Check the orange face and ivory marking.
test "$(wc -c < orbit.ppm)" -eq $((15 + 768 * 512 * 3))
sample() {
    od -An -tu1 -j "$((15 + 3 * ($2 * 768 + $1)))" -N3 "$3"
}
set -- $(sample 384 256 orbit.ppm)
test "$1" -gt 160 && test "$3" -lt 100 || exit 1
set -- $(sample 280 300 orbit.ppm)
test "$1" -gt 170 && test "$2" -gt 170 && test "$3" -gt 130 || exit 1
sha256sum orbit.ppm

# The second request adds a cube. Check both faces and the gap between them.
timeout 60 "$engine" scene --stdin --backend vulkan --frames 1 --capture pair.ppm <"$pair" >pair.json || { cat pair.json; exit 1; }
cat pair.json
grep -Fq '"triangles":24' pair.json
set -- $(sample 220 270 pair.ppm)
test "$1" -gt 160 && test "$3" -lt 100 || exit 1
set -- $(sample 410 270 pair.ppm)
test "$1" -lt 100 || exit 1
set -- $(sample 480 330 pair.ppm)
test "$1" -gt 160 && test "$3" -lt 100 || exit 1
sha256sum pair.ppm

if [ "$display" = wayland ]; then
    # Weston has a window manager. The bare Xvfb job has none to honor fullscreen.
    timeout 60 "$engine" scene --backend vulkan --fullscreen --width 641 --height 480 \
        --frames 1 --capture fullscreen.ppm >fullscreen.json
    grep -Fq '"fullscreen":true' fullscreen.json
    grep -Fq '"requested_width":641' fullscreen.json
    grep -Fq '"requested_height":480' fullscreen.json
    test "$(head -n 2 fullscreen.ppm | tail -n 1)" = "768 512"
    test "$(wc -c < fullscreen.ppm)" -eq $((15 + 768 * 512 * 3))
fi

cd "$repo"
export CRYLESS_REQUIRE_EXACT_SIZE=1
timeout 120 node ci/resolution.mjs "$engine" vulkan "$display"
next_phase analytics
timeout 60 python3 -B tools/benchmarks/analytics.py collect --binary "$engine" --backend vulkan \
    --scenario pair --frames 4 --warmup 0 --runs 1 --capture --output "$dir/analytics.json"
next_phase rust-session
# A cross-built Linux test harness can also run on a minimal Linux guest.
if [ -n "${CRYLESS_SESSION_TEST:-}" ]; then
    timeout 120 "$CRYLESS_SESSION_TEST" --ignored
else
    timeout 120 cargo +stable test --locked --test session -- --ignored
fi
next_phase sdk-tests
EXPECT_DISPLAY="$display" timeout "${CRYLESS_SDK_TEST_TIMEOUT:-90}" node tools/mcp/test.mjs "$engine" --live
next_phase portable-projects
# Two external GLBs, independent rigs and inline geometry across the old slot
# boundary, including capture/reset and pixel invariance after reordering.
timeout 180 python3 -B tools/verify-projects.py "$engine" vulkan
next_phase entity-colliders
timeout 180 python3 -B tools/verify-physics.py "$engine" vulkan
next_phase systems-resources
timeout 180 python3 -B tools/verify-systems.py "$engine" vulkan
next_phase sdk-demo
EXPECT_DISPLAY="$display" timeout 90 node tools/mcp/demo.mjs "${CRYLESS_REVISION:-$(git rev-parse HEAD)}"
check_display
