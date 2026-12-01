#!/bin/bash
# Start the applet in a headless sway session and check that it stays up and
# shows its window. This finds an applet that crashes at start, or that never
# maps a window, on a machine that has no display.
#
# usage: sway-check.sh [--from-disk] [--own-home] [<command> [<argument> ...]]
#
# The command starts the applet; it is the debug binary of Cargo's target
# folder by default (CARGO_TARGET_DIR, else target/). Every
# folder that sway and the applet read or write is a new, empty folder under
# one new folder in ~/.cache/jig/sundog/, so the run leaves nothing behind
# and the applet sees no config: with no place set, it makes no request.
#
# The applet runs four times in the same sway, one after the other: as it
# starts in the panel, then with SUNDOG_OPEN=popup, SUNDOG_OPEN=settings and
# SUNDOG_OPEN=about, which open the popup by themselves on the forecast, the
# settings and the About page, since a headless sway has no pointer to press
# the button with. sway's window tree does not list popups, so those three
# runs pass only when the applet logs that the popup reached the screen on
# the page that was asked for. A command that
# starts with `flatpak run` gets the variable as its --env option, which
# sets it inside the sandbox whatever the caller's environment holds, and
# --die-with-parent, so that stopping one run also stops the applet inside
# the sandbox.
#
# With --own-home, HOME is also a new, empty folder of the run. A Flatpak app
# keeps its data under ~/.var/app/ and not in the XDG folders, so without this
# a run through `flatpak run` would write into the account's home.
#
# With --from-disk, the config sets the Denver place and the cache folder
# holds the recorded Denver answers as saved cache files, ten minutes old.
# Every proxy variable points at a closed local port, so each request of the
# applet fails at once and none leaves the machine. The applet then has to
# log that it shows the saved temperature at start: the only forecast it can
# have is the one on disk. The cache folder also holds a saved alert answer
# with no alert, and the applet has to log that the panel shows no alert
# mark. A second run then sets a place in Dallas, whose saved alert answer
# holds one severe alert and for which no forecast is saved, and the applet
# has to log that the panel shows the alert mark: the red badge, blinking,
# since no alert has been read in a cache folder that holds no store of read
# alerts.
# The first run starts as the applet does in the panel; the second also opens
# the popup, which has to log a body that starts with the alert section.
#
# Each run keeps the applet up for at least 10 s, and then reads the window
# tree and the log every 0.2 s until the window is visible with no frame and
# every line the run needs is in the log, for up to 30 s more. The window
# shows for a moment with a border sway has not settled yet, and a loaded
# machine or a sandbox makes the lines come late, so one reading at a fixed
# time would fail an applet that works. SWAY_CHECK_SETTLE_SECONDS replaces
# the 30 s; the test of the check sets it short for applets that are broken
# on purpose, which can only fail at the deadline.
#
# The standard error of each run goes to its own file in the check's folder.
# Exit 0 when every run passes: the applet still runs after the wait and its
# window is visible. Otherwise exit 1 with the name of the run, the reason
# and the last 20 lines of that run's file.
set -euo pipefail

app_id=io.github.elalonde.sundog
wait_seconds=10
settle_seconds=${SWAY_CHECK_SETTLE_SECONDS:-30}
here=$(dirname -- "$(realpath -- "${BASH_SOURCE[0]}")")
# The weather icons that the binary holds, as files of the source tree.
weather_icons="$here/../data/icons/weather"

# The size in bytes of the weather icon file $1.
icon_size() {
	stat -c %s -- "$weather_icons/$1"
}

from_disk=
own_home=
while [ "$#" -gt 0 ]; do
	case "$1" in
	--from-disk) from_disk=1 ;;
	--own-home) own_home=1 ;;
	*) break ;;
	esac
	shift
done
if [ "$#" -eq 0 ]; then
	# Cargo builds into CARGO_TARGET_DIR when it is set, so the binary is
	# looked for there first; a fixed target/ would run a stale build.
	set -- "${CARGO_TARGET_DIR:-$here/../target}/debug/cosmic-applet-sundog"
fi

fail() {
	echo "sway-check: $*" >&2
	exit 1
}

# A run that fails: its name, the reason, and the end of its log.
fail_run() {
	local name=$1 log=$2
	shift 2
	{
		echo "sway-check: run $name: $*"
		echo "sway-check: the last 20 lines of $name's standard error:"
		tail -n 20 "$log"
		if [ -n "$window_facts" ]; then
			echo "sway-check: what sway knows of $name's window:"
			echo "$window_facts"
		fi
	} >&2
	exit 1
}

for tool in sway swaymsg python3; do
	command -v "$tool" >/dev/null || fail "$tool is missing"
done
[[ $settle_seconds =~ ^[0-9]+$ ]] ||
	fail "SWAY_CHECK_SETTLE_SECONDS is not a number of seconds: $settle_seconds"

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
			stop "$pid"
		fi
	done
	rm -rf -- "$base"
}

# Whether the process runs still: an ended child that has not been waited
# for yet stays in the process table, and kill -0 still finds it there.
running() {
	local state
	state=$(ps -o stat= -p "$1" 2>/dev/null) || return 1
	[[ "$state" != Z* ]]
}

# Stop a child process and wait for it. A sway that is still starting when
# a run fails at once can miss the first signal and would keep a plain wait
# here, and the whole check, waiting for ever; so the signal is sent again
# every second, and after 10 s the process is killed.
stop() {
	local pid=$1 tenth
	kill "$pid" 2>/dev/null || true
	for tenth in $(seq 100); do
		running "$pid" || break
		[ $((tenth % 10)) -eq 0 ] && { kill "$pid" 2>/dev/null || true; }
		sleep 0.1
	done
	if running "$pid"; then
		kill -KILL "$pid" 2>/dev/null || true
	fi
	wait "$pid" 2>/dev/null || true
}
trap cleanup EXIT

# The runtime folder holds the sockets, and Wayland clients refuse one that
# others can read.
mkdir -m 700 "$base/runtime"
mkdir "$base/config" "$base/cache" "$base/state" "$base/data"
# Xwayland is not needed and is often not installed; turning it off keeps a
# missing binary out of the log.
#
# The applet's window floats from the moment it maps. Left to itself, sway
# floats a window only when its minimum size equals its maximum at its
# first frame. libcosmic fixes the window's size, minimum and maximum
# alike, when it first fits the window to the applet's content, and that
# now and then comes after the first frame is drawn: sway then tiles
# the window and keeps its own frame around it for good, although the
# applet asked for none. A floating window gets sway's frame only when it
# asks for one, so with this rule the check reads what the applet asked
# for and not the order of those two events. The panel does not tile its
# applets, so the order matters to this check alone.
{
	printf 'xwayland disable\n'
	printf 'for_window [app_id="%s"] floating enable\n' "$app_id"
} >"$base/sway.conf"

# The display and IPC variables of the caller's own session are removed, so
# that neither sway nor the applet can reach a compositor outside this run.
# The caller's session bus goes too: through it `flatpak run` would ask the
# caller's document portal for a folder under the caller's runtime folder,
# which the sandbox of this run cannot mount, and the applet would not start.
session=(
	env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DISPLAY -u SWAYSOCK -u I3SOCK
	-u DBUS_SESSION_BUS_ADDRESS -u SUNDOG_OPEN
	XDG_RUNTIME_DIR="$base/runtime"
	XDG_CONFIG_HOME="$base/config"
	XDG_CACHE_HOME="$base/cache"
	XDG_STATE_HOME="$base/state"
	XDG_DATA_HOME="$base/data"
)
if [ -n "$own_home" ]; then
	mkdir "$base/home"
	session+=(HOME="$base/home")
fi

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

settings="$base/config/cosmic/$app_id/v1"

# Set the place of the config and write a recorded alert answer for it as a
# saved cache file, ten minutes old, beside any cache files already there.
# Inside the Flatpak, the config and cache folders are the app's own under
# ~/.var/app/, not the caller's, so with a home of its own the same settings
# and files go there too.
seed_place() {
	local latitude=$1 longitude=$2 place=$3 alerts=$4
	mkdir -p "$settings"
	printf '%s' "$latitude" >"$settings/latitude"
	printf '%s' "$longitude" >"$settings/longitude"
	python3 "$here/seed-cache.py" "$base/cache/$app_id" nws "$place" 600 \
		"$here/../tests/data/alerts/live/$alerts.json" ||
		fail "the alert cache file could not be written"
	if [ -n "$own_home" ]; then
		local app_home="$base/home/.var/app/$app_id"
		mkdir -p "$app_home/config/cosmic/$app_id" "$app_home/cache"
		cp -r "$settings" "$app_home/config/cosmic/$app_id/"
		cp -r "$base/cache/$app_id" "$app_home/cache/"
	fi
}

applet_env=()
if [ -n "$from_disk" ]; then
	# The forecast and the alerts are written apart, since each set of
	# recorded answers is moved in time on its own, so that the newest
	# answer of each is ten minutes old.
	recorded="$here/../tests/data/nws/denver"
	python3 "$here/seed-cache.py" "$base/cache/$app_id" nws 39.74,-104.99 600 \
		"$recorded"/{points,forecast,hourly,griddata,stations,observation-kapa}.json ||
		fail "the cache files could not be written"
	seed_place 39.7392 -104.9903 39.74,-104.99 denver-none
	applet_env=(
		HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9
		ALL_PROXY=http://127.0.0.1:9 http_proxy=http://127.0.0.1:9
		https_proxy=http://127.0.0.1:9 all_proxy=http://127.0.0.1:9 NO_PROXY= no_proxy=
	)
fi

command=("$@")

# Read the window tree and the run's log once. Set borders to the borders of
# the applet's visible windows, and lacking to the first thing the run still
# misses, or to nothing when the window and every line the run needs are
# there. The arguments are those of run, and the log's path.
borders=
lacking=
window_facts=
read_state() {
	local name=$1 page=$2 log=$3 tree
	borders=
	lacking=
	window_facts=
	if ! tree=$(swaymsg -s "$ipc" -t get_tree -r); then
		lacking="swaymsg could not read the window tree"
		return 0
	fi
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

	# The applet's window has to be visible and to have no frame: sway reports
	# the border "csd" for a window that draws its own decorations, which for
	# the applet means none. A window with a sway frame would not fit in the
	# panel.
	if [ -z "$borders" ]; then
		lacking="no visible window with app ID $app_id"
		return 0
	fi
	if [ "$borders" != csd ]; then
		lacking="the window of $app_id has the border \"$borders\", not \"csd\": it has a frame"
		# sway reports "csd" only for a floating window that asked to draw
		# its own decorations; a tiled window keeps sway's frame. The rule
		# in sway's config floats the applet's window, so a frame here means
		# that the applet asked for one, or that something tiled the window
		# after all. What sway knows of the window is printed when the run
		# fails for this reason: its type tells a floating window
		# ("floating_con") from a tiled one ("con").
		window_facts=$(python3 -c '
import json, sys
app_id = sys.argv[1]
def nodes(node):
    yield node
    for child in node.get("nodes", []) + node.get("floating_nodes", []):
        yield from nodes(child)
for n in nodes(json.load(sys.stdin)):
    if n.get("app_id") == app_id:
        keys = ("id", "type", "shell", "border", "visible", "rect", "geometry", "pid")
        print(json.dumps({k: n.get(k) for k in keys}))
' "$app_id" <<<"$tree")
		return 0
	fi

	# The popup is not in sway's tree, so the applet's own line tells that the
	# compositor showed it, on the page that the option asked for.
	if [ -n "$page" ]; then
		# The option `popup` names the forecast page; the others name their
		# page as the log line does.
		local shown=$page
		[ "$page" = popup ] && shown=forecast
		if ! grep -q "popup shown: $shown\$" "$log"; then
			lacking="the applet did not log that the popup was shown on the $shown page"
			return 0
		fi
	fi

	# With no config there is no place and no forecast, so the panel has to
	# show sundog's own icon for nothing to show, drawn from the bytes in the
	# binary, and never an icon of the theme. The applet logs each icon it
	# shows, with where it comes from and, for a built-in file, the number of
	# bytes the binary gives for it, which has to be the size of the file.
	case "$name" in
	plain | popup | settings | about)
		if ! grep -q "panel icon: unknown.svg, built in, $(icon_size unknown.svg) bytes\$" "$log"; then
			lacking="the panel did not show the built-in unknown.svg"
			return 0
		fi
		if grep -q 'panel icon: .*, from the theme$' "$log"; then
			lacking="the panel showed an icon of the theme: $(grep 'panel icon: .*, from the theme$' "$log" | head -n 1)"
			return 0
		fi
		;;
	esac

	if [ "$name" = from-disk ]; then
		# The recorded Denver observation is -2 °C, which the panel shows as
		# 28°F. The line comes from the start-up read of the disk, which runs
		# before the first round, and so before any request.
		if ! grep -q 'at start the saved forecast shows 28°F$' "$log"; then
			lacking="the applet did not show the saved temperature at start"
			return 0
		fi
		# The first round follows that line and fails on the closed port as a
		# network error, which shows that its requests went nowhere.
		if ! awk '/at start the saved forecast shows/ { shown = 1 }
			shown && /round failed: network$/ { found = 1 }
			END { exit !found }' "$log"; then
			lacking="no round failed on the closed proxy port after the start"
			return 0
		fi
		# The saved forecast gives a weather icon, which depends on the time
		# of day, so any built-in weather file but the one for nothing to
		# show will do, with the bytes of that file.
		local icon file
		icon=$(grep -o 'panel icon: [a-z0-9-]*\.svg, built in, [0-9]* bytes$' "$log" |
			grep -v 'panel icon: unknown\.svg' | tail -n 1 || true)
		file=$(sed -E 's/^panel icon: ([^,]*),.*/\1/' <<<"$icon")
		if [ -z "$icon" ] || [ ! -f "$weather_icons/$file" ] ||
			[ "$icon" != "panel icon: $file, built in, $(icon_size "$file") bytes" ]; then
			lacking="the panel did not show a built-in weather file for the saved forecast"
			return 0
		fi
		# The saved Denver alert answer holds no alert.
		if ! grep -q 'at start the panel shows no alert mark$' "$log"; then
			lacking="the applet did not show the panel without an alert mark"
			return 0
		fi
	fi

	if [ "$name" = from-disk-alert ]; then
		# The saved Dallas alert answer holds one Freeze Warning, a severe
		# alert that is still active ten minutes after its answer. There is
		# no saved forecast for Dallas, so the mark has to show on a panel
		# with no forecast, as a red badge that blinks because the alert has
		# not been read.
		if ! grep -q 'at start the panel shows the alert mark: severe, #E5484D, blink$' "$log"; then
			lacking="the applet did not show the alert mark of the saved alert"
			return 0
		fi
		# This run also opens the popup, whose body has to start with the
		# alert section and its one row, before the text that says why
		# there is no forecast.
		if ! grep -q 'popup body: Alerts (1 active), message$' "$log"; then
			lacking="the popup did not show the saved alert first in its body"
			return 0
		fi
	fi
	return 0
}

# Fail the run when the applet has exited, with its exit code in the reason.
fail_if_exited() {
	local name=$1 log=$2 when=$3 status
	if ! kill -0 "$applet_pid" 2>/dev/null; then
		status=0
		wait "$applet_pid" || status=$?
		applet_pid=
		fail_run "$name" "$log" "the applet exited with code $status $when"
	fi
}

# One run of the applet: start it, wait, check its window and its log, and
# stop it, so that the next run starts in the same sway with no window of
# this one left. The name is the run's name in messages and in the name of
# its log; the page is the value of SUNDOG_OPEN, or empty for none.
run() {
	local name=$1 page=$2
	local log="$base/applet-$name.log"
	local start=("${command[@]}")
	local open_env=()
	if [ "${start[0]}" = flatpak ] && [ "${start[1]:-}" = run ]; then
		# Without --die-with-parent, stopping `flatpak run` leaves the applet
		# in its sandbox running, and its window would still be in the tree
		# when the next run looks for exactly one.
		local options=(--die-with-parent)
		[ -n "$page" ] && options+=("--env=SUNDOG_OPEN=$page")
		start=(flatpak run "${options[@]}" "${start[@]:2}")
	elif [ -n "$page" ]; then
		open_env=(SUNDOG_OPEN="$page")
	fi

	"${session[@]}" "${applet_env[@]}" "${open_env[@]}" WAYLAND_DISPLAY="$display" \
		"${start[@]}" >"$log" 2>&1 &
	applet_pid=$!

	# Poll during the wait, so that an applet that exits early fails at once
	# and its exit code is in the reason.
	for _ in $(seq $((wait_seconds * 10))); do
		fail_if_exited "$name" "$log" "before $wait_seconds s"
		sleep 0.1
	done

	# Then wait for the window and the log lines, and fail only at the
	# deadline, with the first thing still missing and every border seen.
	local deadline=$((SECONDS + settle_seconds)) seen=
	while :; do
		fail_if_exited "$name" "$log" "before its window and its log lines were complete"
		read_state "$name" "$page" "$log"
		if [ -n "$borders" ] && [[ "; $seen; " != *"; $borders; "* ]]; then
			seen="${seen:+$seen; }$borders"
		fi
		[ -z "$lacking" ] && break
		if [ "$SECONDS" -ge "$deadline" ]; then
			fail_run "$name" "$log" "$lacking after $((wait_seconds + settle_seconds)) s" \
				"(borders seen: ${seen:-none})"
		fi
		sleep 0.2
	done
	# The applet has to be up still after its window settled, not only to
	# have shown it.
	fail_if_exited "$name" "$log" "after its window and its log lines were complete"

	case "$name" in
	plain | popup | settings | about)
		echo "sway-check: with no place the panel shows the built-in unknown.svg and no theme icon"
		;;
	from-disk)
		echo "sway-check: the applet shows the saved temperature at start, before any request"
		echo "sway-check: the panel shows a built-in weather file for the saved forecast"
		echo "sway-check: with no saved alert the panel shows no alert mark"
		;;
	from-disk-alert)
		echo "sway-check: with a saved severe alert the panel shows the blinking red badge"
		echo "sway-check: with a saved severe alert the popup shows the alert section first"
		;;
	esac

	stop "$applet_pid"
	applet_pid=
	echo "sway-check: run $name: the applet runs and shows its window with no frame ($app_id)"
}

if [ -n "$from_disk" ]; then
	run from-disk ""
	# Dallas is listed as a US place, so that the place has the US service
	# by default and its saved alert file is read at start; with its area
	# not known the place would have no provider until a request answers.
	printf '%s' '[(name: None, latitude: 32.7767, longitude: -96.797, area: Inside)]' \
		>"$settings/places"
	seed_place 32.7767 -96.7970 32.78,-96.80 dallas-one
	run from-disk-alert popup
else
	run plain ""
	run popup popup
	run settings settings
	run about about
fi
