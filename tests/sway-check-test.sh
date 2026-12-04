#!/bin/bash
# Test the headless sway check itself: it passes for the real applet without
# writing outside its own folder, also when the window shows only after the
# first 10 s, and it fails for an applet that exits at
# start, for one that stays up but never shows a window, for a window with a
# frame, for a panel icon that the binary does not hold, with no place and
# with a forecast on disk, with a forecast on disk for an applet that does
# not show it or that
# does not show the saved alert, for an applet that ignores the start option
# that opens the popup, for one that exits after the popup opened, for one
# that opens the settings page when asked for the About page, for one
# that exits after the About page opened, and for one whose popup does not
# open on a press at the edge of the panel button.
#
# usage: sway-check-test.sh    (from any folder; the binary must be built)
set -euo pipefail

here=$(dirname -- "$(realpath -- "${BASH_SOURCE[0]}")")
check="$here/../tools/sway-check.sh"
cache_root="$HOME/.cache/jig/sundog"
failures=0

fail() {
	echo "sway-check-test: FAIL: $*" >&2
	failures=$((failures + 1))
}

# The places where sway, the applet or the libraries under them would write
# when the check's folders were not set: the config, cache, state and data
# folders of the user, the folders that Flatpak keeps for its apps, and the
# user's runtime folder with its sockets, each with everything under it.
watched=(
	"$HOME/.config" "$HOME/.cache" "$HOME/.local/state" "$HOME/.local/share"
	"$HOME/.var" "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
)
# Places where a program writes a file of its own at the top, without a
# folder: the home folder itself, and /tmp, where sway puts its socket when
# it has no runtime folder. Only their top level is read, since below it
# lie the user's own files and the folders of other programs.
shallow=("$HOME" /tmp)
# Names that only this applet, sway or libcosmic would create there. Other
# programs of the user may write to the same folders during the test, so a
# file counts only when its name points at this run. The applet's own
# folders carry its app ID, so every file in them counts.
written_by_run='(cosmic|sundog|sway|wayland-|fontconfig|mesa_shader)'

# The check waits up to 30 s after its first 10 s for a window or a log line
# that comes late. An applet that is broken on purpose never gets there, so
# it fails only at that deadline; those cases run with a deadline of 2 s, so
# that the test does not wait half a minute for each of them.
broken_settle=(env SWAY_CHECK_SETTLE_SECONDS=2)

mkdir -p "$cache_root"
marker=$(mktemp "$cache_root/sway-check-test.XXXXXX")
trap 'rm -f -- "$marker"' EXIT
before=$(find "$cache_root" -maxdepth 1 -name 'sway-check.*' | sort)

# The real applet starts, stays up and shows its window, in each way that
# the check runs it: plain, with a forecast on disk, and with a home folder
# of its own.
for mode in plain --from-disk --own-home; do
	options=()
	[ "$mode" = plain ] || options=("$mode")
	if ! "$check" "${options[@]}" >/dev/null; then
		fail "the check fails for the real applet ($mode)"
	fi
done

# Nothing new under the watched folders, apart from the project's own cache
# folder, where the check keeps its run. In the shallow places only the top
# level counts, and only by the name of the entry itself, since the path
# of a folder above it may hold any word.
outside=$(
	{
		find "${watched[@]}" -path "$cache_root" -prune -o -newer "$marker" -print 2>/dev/null
		find "${shallow[@]}" -mindepth 1 -maxdepth 1 -newer "$marker" -printf '%h/%f\t%f\n' \
			2>/dev/null | grep -E $'\t'".*$written_by_run" | cut -f1
	} | grep -E "$written_by_run" || true
)
if [ -n "$outside" ]; then
	fail "the check wrote outside its folder: $(head -n 3 <<<"$outside")"
fi

# The check removes its folder when it ends.
after=$(find "$cache_root" -maxdepth 1 -name 'sway-check.*' | sort)
if [ "$before" != "$after" ]; then
	fail "the check left its folder behind"
fi

# An applet that exits at start makes the check fail.
if "$check" sh -c 'exit 1' 2>/dev/null; then
	fail "the check passes for an applet that exits at start"
fi

# An applet that runs but never maps a window makes the check fail.
if "${broken_settle[@]}" "$check" sleep 60 2>/dev/null; then
	fail "the check passes for an applet that shows no window"
fi

# The real applet with a frame that sway draws around its window makes the
# check fail. The command runs inside the check's session, so it finds the
# session's sway through the runtime folder that the check set.
applet="${CARGO_TARGET_DIR:-$here/../target}/debug/cosmic-applet-sundog"
framed='"$0" & sleep 3
swaymsg -s "$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock)" \
	"[app_id=io.github.elalonde.sundog] border normal" >/dev/null
wait'
if "${broken_settle[@]}" "$check" sh -c "$framed" "$applet" 2>/dev/null; then
	fail "the check passes for an applet window with a frame"
fi

# The real applet whose log says that each icon file it shows is not built
# in, as it would for a name that the binary holds no bytes for, makes the
# check fail: with no place, for want of the built-in unknown.svg, and with a
# forecast on disk, for want of a built-in weather file. Each names its run.
not_built_in='"$0" 2>&1 | sed -u "s/, built in, [0-9]* bytes\$/, not built in/"'
if reason=$("${broken_settle[@]}" "$check" sh -c "$not_built_in" "$applet" 2>&1 >/dev/null); then
	fail "the check passes for an applet whose panel icon is not built in"
elif ! grep -q '^sway-check: run plain: the panel did not show the built-in unknown.svg' <<<"$reason"; then
	fail "the check fails for an applet whose panel icon is not built in, but not for that reason"
fi
if reason=$("${broken_settle[@]}" "$check" --from-disk sh -c "$not_built_in" "$applet" 2>&1 >/dev/null); then
	fail "the check passes for an applet whose weather icon is not built in"
elif ! grep -q '^sway-check: run from-disk: the panel did not show a built-in weather file' <<<"$reason"; then
	fail "the check fails for an applet whose weather icon is not built in, but not for that reason"
fi

# The real applet that starts only 11 s after the check started it shows its
# window after the first 10 s are over, as a slow machine or sandbox may. A
# single reading at 10 s would fail it; the check waits for the window and
# passes.
late='sleep 11; exec "$0"'
if ! "$check" sh -c "$late" "$applet" >/dev/null; then
	fail "the check fails for an applet whose window shows after 10 s"
fi

# The real applet started with an empty cache folder of its own, so that it
# cannot find the saved forecast, makes the check with a forecast on disk
# fail.
no_cache='XDG_CACHE_HOME="$XDG_CACHE_HOME/empty" exec "$0"'
if "${broken_settle[@]}" "$check" --from-disk sh -c "$no_cache" "$applet" 2>/dev/null; then
	fail "the check passes for an applet that does not show the saved forecast"
fi

# The real applet whose saved alert answer is removed before it starts finds
# no alert on disk, so the run with a saved severe alert makes the check with
# a forecast on disk fail, and names that run; the run before it, whose saved
# answer holds no alert, still passes.
no_alerts='rm -f -- "$XDG_CACHE_HOME/io.github.elalonde.sundog/nws-alerts.json"; exec "$0"'
if reason=$("${broken_settle[@]}" "$check" --from-disk sh -c "$no_alerts" "$applet" 2>&1 >/dev/null); then
	fail "the check passes for an applet that does not show the saved alert"
elif ! grep -q '^sway-check: run from-disk-alert: ' <<<"$reason"; then
	fail "the check fails for an applet that does not show the saved alert, but not in the alert run"
fi

# With --own-home the applet's HOME is an empty folder beside its cache
# folder, inside the check's own folder, where `flatpak run` keeps the app's
# data. The wrapper starts the applet only in that case, so the check passes
# with the option and fails without it.
own_home='[ "$(dirname -- "$HOME")" = "$(dirname -- "$XDG_CACHE_HOME")" ] &&
	[ -z "$(ls -A -- "$HOME")" ] && exec "$0"'
if ! "$check" --own-home sh -c "$own_home" "$applet" >/dev/null; then
	fail "the check with --own-home does not give the applet a HOME of its own"
fi
if "$check" sh -c "$own_home" "$applet" 2>/dev/null; then
	fail "the check without --own-home gives the applet another HOME"
fi

# The real applet started with the start option removed shows no popup, so
# the run with SUNDOG_OPEN=popup makes the check fail, and names that run.
ignored='unset SUNDOG_OPEN; exec "$0"'
if reason=$("${broken_settle[@]}" "$check" sh -c "$ignored" "$applet" 2>&1 >/dev/null); then
	fail "the check passes for an applet that ignores the start option"
elif ! grep -q '^sway-check: run popup: ' <<<"$reason"; then
	fail "the check fails for an applet that ignores the start option, but not in the popup run"
fi

# The real applet that is stopped a few seconds after the start option has
# opened its popup makes the check fail: the applet has to stay up with the
# popup open, not only show it.
exits='[ -n "${SUNDOG_OPEN:-}" ] || exec "$0"
"$0" & pid=$!
sleep 4
kill "$pid"
wait "$pid"
exit 0'
if reason=$("$check" sh -c "$exits" "$applet" 2>&1 >/dev/null); then
	fail "the check passes for an applet that exits after the popup opens"
elif ! grep -q '^sway-check: run popup: the applet exited' <<<"$reason"; then
	fail "the check fails for an applet that exits after the popup opens, but not for that reason"
fi

# The real applet started with `SUNDOG_OPEN=about` turned into `settings`
# shows its popup, but on the settings page, so the run with
# SUNDOG_OPEN=about makes the check fail, and names that run; the three runs
# before it still pass.
about_as_settings='[ "${SUNDOG_OPEN:-}" = about ] && export SUNDOG_OPEN=settings
exec "$0"'
if reason=$("${broken_settle[@]}" "$check" sh -c "$about_as_settings" "$applet" 2>&1 >/dev/null); then
	fail "the check passes for an applet that opens the settings page for about"
elif ! grep -q '^sway-check: run about: the applet did not log that the popup was shown on the about page' <<<"$reason"; then
	fail "the check fails for an applet that opens the settings page for about, but not in the about run"
fi

# The real applet that is stopped a few seconds after the About page has
# opened makes the check fail in the about run: the applet has to stay up
# with that page open too.
about_exits='[ "${SUNDOG_OPEN:-}" = about ] || exec "$0"
"$0" & pid=$!
sleep 4
kill "$pid"
wait "$pid"
exit 0'
if reason=$("$check" sh -c "$about_exits" "$applet" 2>&1 >/dev/null); then
	fail "the check passes for an applet that exits after the About page opens"
elif ! grep -q '^sway-check: run about: the applet exited' <<<"$reason"; then
	fail "the check fails for an applet that exits after the About page opens, but not for that reason"
fi

# The real applet whose log loses the line that the popup was shown, in the
# run that presses the panel button at its edges, looks like an applet whose
# edge presses open nothing. Only that run sets WAYLAND_DEBUG, so the runs
# before it still pass, and the check fails at the first edge, the top.
edge_dead='[ -n "${WAYLAND_DEBUG:-}" ] || exec "$0"
"$0" 2>&1 | sed -u "/popup shown: forecast\$/d"'
if reason=$("${broken_settle[@]}" "$check" sh -c "$edge_dead" "$applet" 2>&1 >/dev/null); then
	fail "the check passes for an applet whose popup does not open at the edges"
elif ! grep -q '^sway-check: run edges: the press at the top edge ([0-9]*,[0-9]*) did not open the popup' <<<"$reason"; then
	fail "the check fails for an applet whose popup does not open at the edges, but not for that reason"
fi

if [ "$failures" -ne 0 ]; then
	exit 1
fi
echo "sway-check-test: the check passes for the applet and fails for broken ones"
