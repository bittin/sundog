# Sundog

![The Sundog app icon, a small sun](data/icons/hicolor/scalable/apps/io.github.elalonde.sundog.svg)

Sundog is a weather applet for the COSMIC panel. It shows the temperature
and the weather at your place, and a click opens a popup with the forecast.

- The panel icon shows the temperature and a weather icon that follows the
  time of day. Its tooltip gives a short forecast and the age of the data.
- The popup shows the current conditions, the next 24 hours and the next 5
  days. Click an hour or a day to read its forecast in words.
- Weather alerts for places in the United States appear as cards in the
  popup and as a `!` on the panel icon.
- Sundog has two weather sources: the US National Weather Service for the
  United States, and Open-Meteo for anywhere in the world.
- On the settings page you find places by name or add them by coordinates,
  and you choose the units, the clock and the decimal mark.
- When you are offline, Sundog shows the forecast it saved last and tells
  you how old it is.
- The About page shows the version and the state of the data sources, and
  copies the details for a bug report.
- Sundog follows the light or dark theme of COSMIC and the font you chose.
- Its texts are in seven languages.

Sundog is not made or endorsed by the US National Weather Service or by
Open-Meteo.

## Install

Download `sundog-<version>.flatpak` from the
[release page](https://github.com/elalonde/sundog/releases) and install it
for your account:

```
flatpak install --user sundog-<version>.flatpak
```

Flatpak fetches the runtime that Sundog needs from Flathub.

A bundle that you build yourself with `make flatpak` installs the same way:

```
flatpak install --user target/flatpak/sundog.flatpak
```

To remove Sundog:

```
flatpak uninstall --user io.github.elalonde.sundog
```

## Add Sundog to the panel

1. Open COSMIC Settings and go to Desktop, then Panel.
2. Choose Configure panel applets, then Add applet.
3. Pick Sundog from the list. A search for "weather" finds it too.

Sundog starts with no place, so the panel shows `--°F` and a cloud with a
question mark. Click it, press `Settings` and add your place as shown under
[Settings](#settings).

## The panel icon

The panel shows the temperature next to an icon of the current weather.
The icons are Sundog's own, drawn in a light and a dark version, and both
weather sources use them.

The icon follows the time of day at your place: sunrise, day, sunset and
night. On a clear or partly cloudy night it shows the moon in its current
phase while the moon is up. Sundog works out the sun and the moon on your
computer, from the place and the clock.

Hold the pointer over the icon to see its tooltip. It names a town near
your place and gives the weather, the temperature and the next period of
the forecast. The last line says how old the data is, such as
`Updated 5 min ago`.

Before the first forecast arrives, the panel shows `--°F` (or `--°C`) and
the tooltip says `Waiting for the forecast`. With no place set, the tooltip
says `No place set`.

Click anywhere on the panel button to open the popup.

## The popup

The popup opens on the forecast, with the name of your place at the top.
Two buttons at the bottom open `Settings` and `About Sundog`.

The current conditions come first: the weather icon, the temperature and
the condition, and today's high and low. Tiles below them show
`Feels like`, `Wind` with gusts, `Humidity`, `Precipitation`, `Snow` and
`Updated`. A line under the tiles says where the values come from, such as
`Measured at KAPA at 11:35 AM` for a weather station.

The `Next 24 hours` card shows the icon, the temperature and the chance of
precipitation for every hour. Scroll it sideways to see the later hours.
Hover over an hour for a tooltip with its forecast in a few words.

Click an hour to read its forecast in words under the card. It gives the
conditions, the temperature and feels like, wind and gusts, the chance and
amount of rain or snow, humidity and dew point. From the keyboard, reach the hour with Tab
and press Enter. Click the hour again, press Escape or press `Back to now`
to close the text. A click on another hour moves the text there.

Under the hours, `5 days` lists the days from tomorrow with their icons,
their highs and lows, and a bar that shows the range. Hover over a day's
icon for its forecast in a few words.

Click a day to see its hours in the card. The day's forecast text opens
under the row of days, and the popup scrolls to it. A click on a day also
closes the text of an hour. `Back to now` brings back the next 24 hours and
closes both texts.

## Alerts

![The Sundog popup for Denver with a Winter Storm Warning card above the current conditions, and a red alert mark on the panel icon](docs/screenshots/alerts.png)

For a place in the United States, Sundog shows the active alerts of the US
National Weather Service: warnings, watches, advisories and statements. It
checks them at every refresh, together with the forecast.

Every alert is a card at the top of the forecast page. The card shows the
title, a chip such as `Severity: Severe`, one line on what the alert is
about, and its times. Press `Show the full NWS statement` to read the whole
statement inside the card. The popup shows two cards, and a line such as
`and 2 more alerts` opens the rest.

When the alerts could not be refreshed, a line that starts with
`Alerts could not be updated` says why. Sundog keeps showing the alerts it
has until they end.

While an alert is active, the panel icon carries a `!` in the colour of the
most serious alert. It is red for an extreme or severe alert, amber for a
moderate one, and grey for a minor or unknown one. The mark blinks until
you open the popup, then stays while the alert lasts. A new or updated
alert makes it blink again.

The tooltip of the panel icon adds the title of the first alert and the
number of the others, such as `Winter Storm Warning and 2 more`.

The setting `Alert mark on the panel` chooses how the mark shows:
`Blink every 1 s` up to `Blink every 5 s`, `Steady (no blink)` or `Off`.
The default is `Blink every 2 s`.

Open-Meteo has no alerts. A place that uses it shows a crossed-out bell at
the top of the popup, and its tooltip says
`Alerts are not supported by Open-Meteo` and what to do instead. The last
line of the panel's tooltip says the same, and the panel shows no mark.

A place in the United States can use Open-Meteo for its forecast and still
get the alerts of the US National Weather Service. The switch
`Show US NWS alerts with other weather sources` does this, and it is on by
default.

## Weather sources

Sundog has two weather sources. The US National Weather Service gives the
forecast and the alerts for places in the United States and its
territories. Open-Meteo gives the forecast for any place in the world, with
no alerts.

Every place in `My places` has its own source. The list in its row offers
`Default`, `US National Weather Service` and `Open-Meteo`. `Default` uses
the National Weather Service for a place in the United States and
Open-Meteo for a place anywhere else.

`New places use` sets the source that a place starts with when you add it.

## Settings

![The Sundog settings page with the empty My places list, the Add a place card with its search and coordinates fields, and the Units and formats items](docs/screenshots/settings.png)

Open the popup and press `Settings`. A change applies as soon as you make
it. `Back` returns to the forecast.

### My places

`My places` holds up to 10 places. Click a place to make it the current
one, or click its bin to remove it.

### Add a place

In the card `Add a place`, type a town in the search field, press `Search`
and pick a result. Or type coordinates in the field
`Latitude, longitude` and press `Add`. The new place joins My places and
becomes the current place.

These examples work as typed:

| Field | Form | Type this | You get |
| --- | --- | --- | --- |
| Search | a town name | `Denver` | first result `Denver, Colorado, United States` |
| Search | a US town with its state | `Leadville, CO` | first result `Leadville, Colorado, United States` |
| Search | a town outside the US | `Paris` | first result `Paris, Île-de-France Region, France` |
| Search | a name with accents | `Zürich` | first result `Zurich, Canton of Zurich, Switzerland` |
| Coordinates | decimals with a comma | `39.74, -104.99` | the place `39.74, -104.99` |
| Coordinates | decimals with a space | `39.74 -104.99` | the place `39.74, -104.99` |
| Coordinates | degree signs | `48.26°, -113.91°` | the place `48.26, -113.91` |
| Coordinates | hemisphere letters | `48.26°N 113.91°W` | the place `48.26, -113.91` |
| Coordinates | south and east | `33.87S 151.21E` | the place `-33.87, 151.21` |

Type the latitude first. South and west are negative numbers, or the
letters S and W.

A place that you add by coordinates shows them as its title, such as
`39.74, -104.99`, with `Typed coordinates` under it. Once the first
forecast arrives, the name of a nearby town becomes its title.

### Units and formats

`Units and formats` has three items. They start at `System settings`,
which follows COSMIC Settings until you choose a value.

| Item | Choices | `System settings` takes |
| --- | --- | --- |
| `Units` | `System settings`, `°F, mph, in`, `°C, km/h, cm` | °F when your region is the United States, °C elsewhere |
| `Clock` | `System settings`, `12-hour (6:10 PM)`, `24-hour (18:10)` | the 24-hour time switch of the COSMIC clock |
| `Decimal mark` | `System settings`, `0.6`, `0,6` | the number format of your region |

The decimal mark is used for snow amounts. A new region in COSMIC Settings
applies after your next login.

### Refresh and defaults

`Refresh every` sets how often Sundog asks for a new forecast: `5 min`,
`10 min`, `15 min`, `30 min`, `1 h` or `2 h`. The default is 15 minutes.

`Restore Defaults` puts every setting back to its default and empties
My places. Sundog asks first, since this cannot be undone.

Sundog keeps your settings in `~/.config/cosmic/io.github.elalonde.sundog/v1/`,
and the page writes them for you.

## Offline and old data

Sundog saves the forecast and the alerts it receives. When it starts, it
shows the saved data for your place at once, before it asks for anything
new.

When Sundog cannot reach the weather service, the popup says
`Unable to reach the weather service since` and the time. The tooltip of
the panel icon says what failed.

When the data gets too old to trust, the panel adds its age after the
temperature, such as `72°F · 3h`. The popup then says `Out of date` with
the time of the last update.

Sundog refreshes at the interval of `Refresh every`, and at once when your
computer wakes from a suspend. When an update fails, it keeps trying and
waits longer after every failure. The panel is current again within 15
minutes of the network coming back.

## About Sundog

Press `About Sundog` in the popup to see the version of Sundog, how it was
installed and its licence. `Data sources` lists the services for the
forecast, the alerts and the place search, with the places that use them
and when they last answered. `Links` opens the homepage, the source code,
the page to report a problem and the third-party notices.

`Copy details` copies the facts on the page as text, ready to paste into a
bug report.

## Theme and font

The panel icon and the popup follow the light or dark theme of COSMIC.

The text uses the font you chose in COSMIC Settings. Sundog ships no font
of its own and sizes the panel and the popup to fit yours.

## Languages

Sundog's texts are in English, German, Spanish, French, Italian, Brazilian
Portuguese (`pt-BR`) and Swedish. Sundog takes the language of your session
when it starts, and falls back to English for a language it does not have.
A change of language applies the next time Sundog starts.

The units follow `Units and formats`, not the language. Texts from the
weather services, such as alert statements, show as the service sent them.
The place search gives names in Sundog's language when it has them, so its
results can differ from the English examples under [Settings](#settings).

The translations are machine-assisted, and corrections are welcome. To add
a language, add the file `i18n/<tag>/sundog.ftl`, where `<tag>` is a
language tag such as `nl`, and translate the messages of
`i18n/en/sundog.ftl`. The build picks up the new file with no change to
the code.

## Build

You need Rust, git, python3, pkg-config, the development files of
xkbcommon, and AppStream. Rustup installs the Rust version named in
`rust-toolchain.toml`. On Debian:

```
apt install git python3 pkg-config libxkbcommon-dev appstream
```

Then build and test:

```
make check
```

`make check` checks the format, runs Clippy and the tests, and checks the
licences. The first build compiles libcosmic and takes about ten minutes.
The last stage looks for a terms file that only the project's own setup
has. In a clone of your own, run `CI=true make check` instead, as the CI
does.

`make flatpak` builds the Flatpak bundle and needs `flatpak` and
`flatpak-builder`. On its first run it downloads the runtimes from Flathub
into a Flatpak installation of its own, apart from yours. The builder's
files, the repository and the bundle go under `target/flatpak/`, and the
bundle is `target/flatpak/sundog.flatpak`.

A release uses four more targets:

- `make version-bump VERSION=X.Y.Z` sets the version in `Cargo.toml`,
  `Cargo.lock` and `VERSION`. For a version with no label such as `-dev`,
  it also writes the release and its date into the metainfo file.
- `make package` builds the bundle and copies it to
  `dist/sundog-<version>.flatpak`.
- `make package-check` installs that copy and starts it in a headless sway.
  `make flatpak` runs both of these targets.
- `make source-archive` writes `dist/sundog-<version>-source.tar.gz`, which
  holds the source and every crate it builds from.

Every release publishes the source archive `sundog-<version>-source.tar.gz`
next to the bundle. It needs no network: unpack it and run `make` in its
top folder, or `CI=true make check` to test it.

## Testing

The tests of `make check` use recorded answers of the weather services and
never go online.

`make sway-check` starts a headless sway session and runs Sundog in it,
once for every case below. A run passes when the applet keeps running for
at least 10 seconds and shows its window without a frame.

- Sundog as it starts in the panel.
- `SUNDOG_OPEN=popup`, `SUNDOG_OPEN=settings` and `SUNDOG_OPEN=about`. The
  popup has to open on that page and reach the screen.
- One run `lang-<tag>` for every shipped translation. It repeats the popup
  run with `LC_ALL` set to that language, and fails when a text is cut.
- Last, the edge run. It presses the panel button at the middle of every
  edge, and the popup has to open with no resize border in the way.

Then `tools/sway-check.sh --from-disk` starts Sundog with saved answers.
With a saved Denver forecast, the panel has to show the saved temperature
before any request. With a saved severe alert, the mark has to blink, and
with the popup open the alert comes first and the mark is steady.

Last, `tests/sway-check-test.sh` tests the check itself. The check has to
fail for an applet that exits at start, shows no window, ignores
`SUNDOG_OPEN` or breaks any other condition of the runs.

Every run uses new, empty folders, so the check reads none of your settings
and sends no request to the weather services.

`SUNDOG_OPEN` is a test aid. Set it to `popup`, `settings` or `about`, and
Sundog opens the popup on that page once its panel window shows. A headless
sway has no pointer to click with. Any other value is ignored.

`make flatpak` makes the same runs through `flatpak run`, with the saved
answers, and passes `SUNDOG_OPEN` as an `--env=` option. It skips the edge
run, since the pointer helper it needs is not in the bundle.

`make lang-fit` checks that no shipped translation cuts a text at the
popup's narrowest width. It reads the shipped catalogs, which an unfinished
translation can break, so it is not part of `make check`.

`make check-de` runs `make check` under the German locale `de_DE.UTF-8`,
once set by `LANG` and once by `LC_ALL`. It catches a test that compares a
text with English but forgets to choose English. The locale has to be
installed.

`make screenshots` makes the pictures of this README again,
`docs/screenshots/settings.png` and `docs/screenshots/alerts.png`. It runs
Sundog in its own headless sway session on recorded answers, and needs the
capture program `grim`.

## Credits

The forecast of a place on Open-Meteo is
[weather data by Open-Meteo.com](https://open-meteo.com/), under the licence
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Sundog converts
the units and rounds the values. Open-Meteo lists the weather models and
services behind its data at
[open-meteo.com/en/licence](https://open-meteo.com/en/licence). Sundog is
free, and it uses Open-Meteo's free API, which is for non-commercial use.

For a place on the US National Weather Service, the forecast and the alerts
are data of the [National Weather Service](https://www.weather.gov/).

The place search uses the
[Open-Meteo geocoding API](https://open-meteo.com/), with location data
from [GeoNames](https://www.geonames.org/) under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

Sundog shows these credits too. The settings page names the place search
and GeoNames under the search field. For a place on Open-Meteo, the popup
credits it under the current conditions. The About page names every data
source.

## Licence

Sundog is under the MIT licence, in `LICENSE`. `THIRD-PARTY.md` lists the
licences of the libraries it is built from, and ends with the data credits
and the text of CC BY 4.0. `THIRD-PARTY-NOTICES` holds the same text under
the name that a release publishes. `SOURCE-OFFER` says where to get the
source of those libraries. The bundle carries `LICENSE`, `THIRD-PARTY.md`
and `SOURCE-OFFER` in `/app/share/licenses/io.github.elalonde.sundog/`.
