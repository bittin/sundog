# sundog

A weather applet for the COSMIC panel. It shows the current temperature and
an icon for the current weather of one place.

The forecast comes from the US National Weather Service (api.weather.gov).
sundog is not made or endorsed by the National Weather Service.

This version is in development: the applet starts in the panel and shows
`--°F` until the forecast is read.

## Build

The build needs Rust (the version in `rust-toolchain.toml`, which rustup
installs on its own), git, python3, pkg-config and the development files of
xkbcommon. On Debian: `apt install git python3 pkg-config libxkbcommon-dev`.

    make check        # format, lints, tests, licence check
    make sway-check   # start the applet in a headless sway and check it stays up

A first build compiles libcosmic and takes about ten minutes.

## Licence

MIT, in `LICENSE`. The licences of the libraries the applet is built from are
in `THIRD-PARTY.md`.
