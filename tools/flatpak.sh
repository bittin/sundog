#!/bin/bash
# Build the Flatpak bundle of the applet, install it, and run it in a headless
# sway through `flatpak run`. This finds a binary that does not start in the
# runtime, or a permission the applet needs and lacks, before the bundle goes
# to a desktop.
#
# usage: flatpak.sh
#
# The runtimes, the builder's state and the installed bundle all stay under
# ~/.cache/jig/sundog/, so the account's own Flatpak installation is never
# touched. The repo, the build folder and the bundle are under
# target/flatpak/. The cargo step of the build has network access to fetch
# the crates of Cargo.lock; the bundle is for a local install and not for
# Flathub, which builds offline.
#
# Exit 0 when the bundle is built, holds the two licence files, and the
# applet runs from it in sway; 1 with the reason otherwise.
set -euo pipefail

app_id=io.github.elalonde.sundog
flathub=https://dl.flathub.org/repo/flathub.flatpakrepo
root=$(realpath -- "$(dirname -- "${BASH_SOURCE[0]}")/..")
cache_root="$HOME/.cache/jig/sundog"
out="$root/target/flatpak"
bundle="$out/sundog.flatpak"

fail() {
	echo "flatpak: $*" >&2
	exit 1
}

for tool in flatpak flatpak-builder bwrap; do
	command -v "$tool" >/dev/null || fail "$tool is missing"
done

# flatpak-builder and `flatpak run` both need a user namespace for their
# sandbox; a host without one cannot run this check at all, which is a
# different failure from a bundle that does not work.
bwrap --unshare-user --ro-bind / / true 2>/dev/null ||
	fail "this host cannot start a Flatpak sandbox: no user namespaces"

export FLATPAK_USER_DIR="$cache_root/flatpak-user"
mkdir -p "$FLATPAK_USER_DIR" "$out"
flatpak remote-add --user --if-not-exists flathub "$flathub"

flatpak-builder --user --install-deps-from=flathub --force-clean \
	--state-dir="$cache_root/flatpak-builder" --repo="$out/repo" \
	"$out/build" "$root/flatpak/$app_id.json"
flatpak build-bundle --runtime-repo="$flathub" "$out/repo" "$bundle" "$app_id"
echo "flatpak: built $bundle"

# A second install of the same app ID would refuse; --reinstall replaces the
# copy of an earlier run.
flatpak install --user --noninteractive --reinstall "$bundle"

# The bundle is a binary distribution of the libraries it is built from, so
# it has to carry their notices beside the applet's own licence.
location=$(flatpak info --user --show-location "$app_id") ||
	fail "$app_id is not installed after the install"
licences="$location/files/share/licenses/$app_id"
for name in LICENSE THIRD-PARTY.md; do
	cmp -s "$root/$name" "$licences/$name" ||
		fail "the bundle does not hold $name as it is in the tree"
done
echo "flatpak: the bundle holds LICENSE and THIRD-PARTY.md"

"$root/tools/sway-check.sh" --own-home flatpak run --user "$app_id"

# With the Denver place and its saved forecast in the app's own folders, the
# applet inside the sandbox has to read its settings and its cache files and
# show the saved temperature, which a run with no place never shows. The
# proxies that close every request are also passed into the sandbox by
# name, so that no request of the applet leaves the machine even if
# `flatpak run` drops them from the environment.
no_network=(--env=NO_PROXY= --env=no_proxy=)
for name in HTTP_PROXY HTTPS_PROXY ALL_PROXY http_proxy https_proxy all_proxy; do
	no_network+=("--env=$name=http://127.0.0.1:9")
done
"$root/tools/sway-check.sh" --own-home --from-disk \
	flatpak run --user "${no_network[@]}" "$app_id"
