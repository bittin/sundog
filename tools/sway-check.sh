#!/bin/bash
# Start the applet in a headless sway session and check that it stays up and
# shows its window. This finds an applet that crashes at start, or that never
# maps a window, on a machine that has no display.
#
# usage: sway-check.sh [<command> [<argument> ...]]
#
# The command starts the applet; it is the binary of target/ by default. Every
# folder that sway and the applet read or write is a new, empty folder under
# one new folder in ~/.cache/jig/sundog/, so the run leaves nothing behind
# and the applet sees no config: with no place set, it makes no request.
#
# Exit 0 when the applet still runs after the wait and its window is visible,
# and 1 with the reason otherwise.
set -euo pipefail

app_id=io.github.elalonde.sundog
wait_seconds=10
here=$(dirname -- "$(realpath -- "${BASH_SOURCE[0]}")")

if [ "$#" -eq 0 ]; then
	set -- "$here/../target/debug/cosmic-applet-sundog"
fi

fail() {
	echo "sway-check: $*" >&2
	exit 1
}

for tool in sway swaymsg python3; do
	command -v "$tool" >/dev/null || fail "$tool is missing"
done

cache_root="$HOME/.cache/jig/sundog"
mkdir -p "$cache_root"
base=$(mktemp -d "$cache_root/sway-check.XXXXXX")
sway_pid=
applet_pid=

# Stop both processes and remove the folder however the script ends, so that
# a failed run does not leave a compositor running or files behind.
cleanup() {
	local pid
	for pid in "$applet_pid" "$sway_pid"; do
		if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
			kill "$pid" 2>/dev/null || true
			wait "$pid" 2>/dev/null || true
		fi
	done
	rm -rf -- "$base"
}
trap cleanup EXIT

# The runtime folder holds the sockets, and Wayland clients refuse one that
# others can read.
mkdir -m 700 "$base/runtime"
mkdir "$base/config" "$base/cache" "$base/state" "$base/data"
# Xwayland is not needed and is often not installed; turning it off keeps a
# missing binary out of the log.
printf 'xwayland disable\n' >"$base/sway.conf"

# The display and IPC variables of the caller's own session are removed, so
# that neither sway nor the applet can reach a compositor outside this run.
session=(
	env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DISPLAY -u SWAYSOCK -u I3SOCK
	XDG_RUNTIME_DIR="$base/runtime"
	XDG_CONFIG_HOME="$base/config"
	XDG_CACHE_HOME="$base/cache"
	XDG_STATE_HOME="$base/state"
	XDG_DATA_HOME="$base/data"
)

"${session[@]}" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
	sway -c "$base/sway.conf" >"$base/sway.log" 2>&1 &
sway_pid=$!

# sway names its Wayland socket and its IPC socket when it is ready; wait up to
# 10 s for both.
display=
ipc=
for _ in $(seq 100); do
	kill -0 "$sway_pid" 2>/dev/null || fail "sway exited at start: $(tail -n 3 "$base/sway.log")"
	display=$(find "$base/runtime" -maxdepth 1 -name 'wayland-*' ! -name '*.lock' -printf '%f\n' | head -n 1)
	ipc=$(find "$base/runtime" -maxdepth 1 -name 'sway-ipc.*.sock' | head -n 1)
	[ -n "$display" ] && [ -n "$ipc" ] && break
	sleep 0.1
done
if [ -z "$display" ] || [ -z "$ipc" ]; then
	fail "sway did not open its sockets within 10 s"
fi

"${session[@]}" WAYLAND_DISPLAY="$display" "$@" >"$base/applet.log" 2>&1 &
applet_pid=$!

# Poll during the wait, so that an applet that exits at start fails at once
# and its exit code is in the reason.
for _ in $(seq $((wait_seconds * 10))); do
	if ! kill -0 "$applet_pid" 2>/dev/null; then
		status=0
		wait "$applet_pid" || status=$?
		applet_pid=
		fail "the applet exited with code $status before $wait_seconds s: $(tail -n 3 "$base/applet.log")"
	fi
	sleep 0.1
done

# The applet's window has to be visible and to have no frame: sway reports the
# border "csd" for a window that draws its own decorations, which for the
# applet means none. A window with a sway frame would not fit in the panel.
tree=$(swaymsg -s "$ipc" -t get_tree -r) || fail "swaymsg could not read the window tree"
borders=$(python3 -c '
import json, sys
app_id = sys.argv[1]
def nodes(node):
    yield node
    for child in node.get("nodes", []) + node.get("floating_nodes", []):
        yield from nodes(child)
print(" ".join(n.get("border", "none") for n in nodes(json.load(sys.stdin))
               if n.get("app_id") == app_id and n.get("visible")))
' "$app_id" <<<"$tree")
[ -n "$borders" ] || fail "no visible window with app ID $app_id after $wait_seconds s"
[ "$borders" = csd ] || fail "the window of $app_id has the border \"$borders\", not \"csd\": it has a frame"

echo "sway-check: the applet runs and shows its window with no frame ($app_id)"
