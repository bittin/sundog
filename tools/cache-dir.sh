# Set cache_root, the folder where the build and test tools keep their large
# state: the Flatpak runtimes, and the scratch folders of the headless runs.
#
# This file is sourced, not run. Every tool that needs the folder sources it,
# so that all of them share one folder and one way to choose it.
#
# SUNDOG_CACHE_DIR names the folder. When it is unset or empty, the folder is
# sundog-build in the cache folder of the account: XDG_CACHE_HOME, or
# ~/.cache when that is unset or empty too. A tool sources this file before
# it gives the applet a cache folder of its own through XDG_CACHE_HOME;
# otherwise the state would land in that scratch folder and be removed with
# it.
#
# A relative SUNDOG_CACHE_DIR ends the tool with exit 1: it would name
# another folder as soon as a program runs in another working folder.
cache_root=${SUNDOG_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/sundog-build}
if [[ -n ${SUNDOG_CACHE_DIR:-} && $SUNDOG_CACHE_DIR != /* ]]; then
	echo "SUNDOG_CACHE_DIR is not an absolute path: $SUNDOG_CACHE_DIR" >&2
	exit 1
fi
mkdir -p -- "$cache_root"
