# sundog

A weather applet for the COSMIC panel. It shows the current temperature and
an icon for the current weather of one place, and a tooltip with the age of
the data.

The forecast comes from the US National Weather Service (api.weather.gov), so
the applet works for places in the United States. sundog is not made or
endorsed by the National Weather Service.

## Build

The build needs Rust (the version in `rust-toolchain.toml`, which rustup
installs on its own), git, python3, pkg-config and the development files of
xkbcommon. On Debian: `apt install git python3 pkg-config libxkbcommon-dev`.

    make check        # format, lints, tests, licence check
    make sway-check   # start the applet in a headless sway and check it stays up
    make flatpak      # build the Flatpak bundle and start it in a headless sway

A first build compiles libcosmic and takes about ten minutes. `make flatpak`
also needs `flatpak` and `flatpak-builder`; it downloads the runtimes from
Flathub the first time and keeps them, with the builder's files, under
`~/.cache/jig/sundog/`, apart from your own Flatpak installation. The bundle
is `target/flatpak/sundog.flatpak`.

## Install

Install the bundle for your account; Flatpak fetches the runtime it needs
from Flathub:

    flatpak install --user target/flatpak/sundog.flatpak

To remove it:

    flatpak uninstall --user io.github.elalonde.sundog

## Add the applet to the panel

Open COSMIC Settings, go to Desktop, then Panel, then Configure panel
applets, choose Add applet, and pick Weather. The applet shows `--°F` until a
place is set and the first forecast is read.

## Set the place and the unit

This version has no settings window yet. The settings are files in
`~/.config/cosmic/io.github.elalonde.sundog/v1/`, one value per file, in the
RON form that COSMIC uses. The applet reads a changed file at once, with no
restart. For Denver, in degrees Celsius:

    dir=~/.config/cosmic/io.github.elalonde.sundog/v1
    mkdir -p "$dir"
    printf 'Some(39.74)' > "$dir/latitude"
    printf 'Some(-104.99)' > "$dir/longitude"
    printf 'Celsius' > "$dir/unit"

| File | Value | Default |
| --- | --- | --- |
| `latitude` | `Some(<degrees>)`, from -90 to 90, north positive | none |
| `longitude` | `Some(<degrees>)`, from -180 to 180, east positive | none |
| `unit` | `Celsius` or `Fahrenheit` | `Fahrenheit` |
| `refresh_minutes` | minutes between two updates, such as `15` | `15` |

The place is set only when both coordinates are there and in range; with no
place, the applet makes no request. A file that is missing or does not read
gives that setting its default.

## Licence

MIT, in `LICENSE`. The licences of the libraries the applet is built from are
in `THIRD-PARTY.md`; the bundle carries both files in
`/app/share/licenses/io.github.elalonde.sundog/`.
