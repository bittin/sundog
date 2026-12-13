# Sundog

![The app icon of Sundog, a sun pup](data/icons/hicolor/scalable/apps/io.github.elalonde.sundog.svg)

Sundog is a weather applet for the COSMIC panel, listed under that name in
COSMIC Settings, with the sun pup above as its app icon. It shows the
current temperature and an icon for the current weather of one place, and a
tooltip with a brief forecast and the age of the data. A click on it opens a
popup with the active weather alerts, the current conditions, the next 24
hours and the days ahead, a settings page and an About page.

For a place in the United States, the forecast and the alerts come from the
US National Weather Service (api.weather.gov); for a place elsewhere, the
forecast comes from Open-Meteo (open-meteo.com), which has no alerts. Each
place can also be set to either source in the settings page. Sundog is not
made or endorsed by the National Weather Service or by Open-Meteo.

## Install

Each release publishes the Flatpak bundle `sundog-<version>.flatpak` on the
release page
[`https://github.com/elalonde/sundog/releases`](https://github.com/elalonde/sundog/releases).
Download it and install it for your account with
`flatpak install --user sundog-<version>.flatpak`; Flatpak fetches the
runtime it needs from Flathub.

A bundle that you build yourself with `make flatpak` installs the same way,
for your account; Flatpak fetches the runtime it needs from Flathub:

    flatpak install --user target/flatpak/sundog.flatpak

To remove it:

    flatpak uninstall --user io.github.elalonde.sundog

## Add the applet to the panel

Open COSMIC Settings, go to Desktop, then Panel, then Configure panel
applets, choose Add applet, and pick Sundog; a search for "weather" finds it
too. The applet shows `--°F` until a place is set and the first forecast is
read.

## The panel icon

The icons on the panel and in the popup are Sundog's own, one for each kind
of weather that the National Weather Service reports, graupel among them, in
a light and a dark version for the panel's theme. Weather of two kinds, such
as snow and sleet, shows both. The weather that Open-Meteo reports takes the
same icons.

The icon of the current conditions follows the time of day at the place:
sunrise, day, sunset and night. At night a clear or partly cloudy sky shows
the moon in its phase while the moon is above the horizon, with stars on a
clear night and clouds over part of the moon on a partly cloudy one; no icon
shows the moon by day. The applet computes the times of sunrise and sunset,
the phase of the moon and whether the moon is up on the device, from the
place's coordinates and the clock, and asks no service for them. The tooltip
names what the icon shows, with the temperature and the next period of the
forecast.

The tooltip also names a town near the place and gives the age of the data,
such as `Updated 5 min ago`. Before the first forecast the applet shows
`--°F` (or `--°C`). When the updates fail and the data it still has is too
old, the panel shows its age after the temperature, such as `72°F · 3h`, and
the tooltip says what failed.

A click anywhere on the applet in the panel, up to its edges, opens the
popup.

While an alert is active, the icon carries a "!" in its corner in the colour
of the alert's level, and by default blinks every 2 s between the plain icon
and the marked one until the popup is opened. The setting "Alert mark on the
panel", on the settings page, chooses a blink every 1 to 5 s
(`Blink every 2 s` is the default), `Steady (no blink)` or `Off`; the section
"Alerts" below tells more.

## The popup

The popup opens on its forecast page. The header shows the place and a menu
with `Settings` and `About Sundog`. When the updates fail, the header says
`Unable to reach the weather service since <time>`.

Under the header are the current conditions: the icon, the temperature and
the condition, today's high and low, and tiles with feels like, wind with
gusts, humidity, precipitation, snow and the time of the update. A line
under them says where the values come from: measured at a station, the
forecast for the hour, or the forecast model of Open-Meteo.

The hours card shows the next 24 hours, each hour with its icon, its
temperature and its chance of precipitation; the strip scrolls sideways.
With the pointer over an hour, a tooltip gives its forecast in a few words.
A click on an hour, or Enter on an hour that you reach with the Tab key,
opens a written forecast of that hour under the hours card: the conditions,
the temperature and what it feels like, the wind and its gusts, the chance
and amount of rain or snow, the humidity and the dew point. A second click
on the same hour, `Escape`, `Back to now` or a press on a day closes it, and
a click on another hour moves it there.

Below the hours are the next 5 days, from tomorrow: each day's icon, its
high and low, and a bar of its range. With the pointer over a day's icon, a
tooltip gives its forecast in a few words, as over an hour. A press on a day
shows that day's hours in the hours card and opens the day's forecast text
under the row of days, scrolled into view. `Back to now` returns the hours
card to the next 24 hours and closes a pressed day and the text of an hour.

## Alerts

The applet shows the active weather alerts of the National Weather Service
for the place: warnings, watches, advisories and statements. They are
checked at each refresh, together with the forecast.

While an alert is active, the icon on the panel blinks every 2 s by default
between the weather icon and the same icon with a "!" in its corner. The
"!" is red for an extreme or severe alert, amber for a moderate one and
grey for a minor alert or one of unknown severity, after the most serious
alert that is active. The setting "Alert mark on the panel" chooses how the
mark shows: a blink every 1 to 5 s, steady (no blink), or off. The tooltip
names the first alert and how many more there are.

The popup shows each active alert as a card at the top, above the
forecast: its title, its level, one line that says what it is, and when it
ends. The level is a chip such as `Severity: Severe`. A press on the card
opens the complete NWS statement in place, in the card: the headline, what
NWS says, what to do, the times, the area and the office that issued it.
The popup shows two cards; when more alerts are active, a line under them
says how many more alerts there are, such as `and 2 more alerts`, and a
press on it shows their cards too. The cards show on the forecast page only:
the settings page and the About page show none, and Back returns to the
cards as they were left, with the same statements open.

The blink stops for every active alert when the popup is opened; the "!"
stays while the alert is active. When NWS updates an alert, the update is a
new alert; it, and any new alert that arrives while the popup is closed,
blinks again until the popup is opened. The applet keeps the alerts that
were seen across a restart.

An alert is shown until its end, also when no new answer arrives, for
example when the network is down: the applet keeps the last alerts it
received, and drops each one once its end has passed. An alert that the
service sends with no end is shown until its message expires, and one
with neither for a day after it was received. When the alerts could
not be updated, the popup says so under the alerts it still shows.

A place whose source has no alerts, such as a place outside the United
States on Open-Meteo, shows a crossed-out bell in the popup's header. Its
tooltip, which a press on the bell also opens, says that alerts are not
supported by that source, and what to do instead: follow your national
weather service, or, for a place in the United States, turn on the alerts
of US NWS in the settings. The last line of the panel's tooltip says the
same, and the panel shows no mark for that place.

## Weather sources

Sundog has two weather sources. The US National Weather Service gives the
forecast and the alerts, for a place in the United States. Open-Meteo gives
the forecast only, for every place in the world; it has no alerts.

Each place has its own source, chosen in `My places` on the settings page.
`Default` gives a place in the United States the forecast of the National
Weather Service, and a place elsewhere the forecast of Open-Meteo; `US NWS`
and `Open-Meteo` keep the place on that source. A place in the United
States whose source is Open-Meteo still gets the alerts of US NWS while the
switch `Show US NWS alerts with other weather sources` is on, as it is by
default.

## Settings

The place, the unit and the refresh interval are set in the settings page of
the popup: click the applet in the panel, then press `Settings`. Each change
applies at once, with no button to save and no restart.

- `My places`: the list of your places, up to 10, with the current place
  marked. Press a place to make it the current one, or its bin to remove it.
  Each place has its own weather source, chosen in the drop-down of its row:
  `Default`, `US NWS` or `Open-Meteo`. `New places use` sets the source that
  a newly added place starts at.
- `Add a place`: type a place name and press `Search`, then pick one of the
  results; or type the coordinates as latitude and longitude, such as
  `39.74, -104.99` or `39.74°N 104.99°W`, and press `Add`. Either way the
  place joins My places and becomes the current place.
- `Units and formats`: the units, the clock and the decimal mark of snow
  amounts, each `System settings` or a fixed choice: `°F, mph, in` or
  `°C, km/h, cm`; 12-hour or 24-hour; `0.6` or `0,6`. Each follows COSMIC
  Settings until you choose a value, and the entry `System settings` names
  what the desktop gives now.
- `Refresh`: how often the forecast is read again, in `Refresh every`.
- `Alerts`: whether a US place whose source is Open-Meteo still gets the
  alerts of US NWS, in `Show US NWS alerts with other weather sources`, and
  how the panel marks an active alert, in `Alert mark on the panel`:
  a blink every 1 to 5 s, `Steady (no blink)` or `Off`.
- `Restore Defaults`: after a question that asks you to confirm, every
  setting and the saved places go back to their defaults. This cannot be
  undone.

Without the page, for example on a machine set up by a script, the same
settings are files in `~/.config/cosmic/io.github.elalonde.sundog/v1/`, one
value per file, in the RON form that COSMIC uses. The page writes these files
too, and the applet reads a changed file at once, with no restart. For Denver,
in degrees Celsius:

    dir=~/.config/cosmic/io.github.elalonde.sundog/v1
    mkdir -p "$dir"
    printf 'Some(39.74)' > "$dir/latitude"
    printf 'Some(-104.99)' > "$dir/longitude"
    printf 'Celsius' > "$dir/unit"

| File | Value | Default |
| --- | --- | --- |
| `latitude` | `Some(<degrees>)`, from -90 to 90, north positive: the current place | none |
| `longitude` | `Some(<degrees>)`, from -180 to 180, east positive: the current place | none |
| `place_name` | `Some("<name>")` or `None`: the name shown for the current place | none |
| `places` | the list of My places, such as `[(name: Some("Denver, CO"), latitude: 39.74, longitude: -104.99)]` | `[]` |
| `unit` | `System`, `Celsius` or `Fahrenheit` | `System` |
| `clock` | `System`, `TwelveHour` or `TwentyFourHour` | `System` |
| `decimal_mark` | `System`, `Point` or `Comma` | `System` |
| `refresh_minutes` | minutes between two updates, such as `15` | `15` |
| `alert_mark` | `Blink(1)` to `Blink(5)`, a blink every 1 to 5 s, `Steady` or `Off`: how the panel marks an active alert | `Blink(2)` |
| `new_place_source` | `None` for `Default`, `Some("nws")` or `Some("open-meteo")`: the source a new place starts at | `None` |
| `alerts_with_other_sources` | `true` or `false`: whether a US place whose source is Open-Meteo gets the alerts of US NWS | `true` |

The place is set only when both coordinates are there and in range; with no
place, the applet makes no request. A file that is missing or does not read
gives that setting its default. The search writes the name of the place it
found to `place_name`; typed coordinates write `None`, and the popup then
names the place by the nearest town that the forecast gives. `place_name` is
not read when no place is set.

`places` holds My places, each with an optional name and its coordinates;
the current place stays in `latitude`, `longitude` and `place_name`. When the
current place is not in the list, as in a setup without `places`, the page
shows it as the first row.

An entry of `places` can also have the fields `source` and `area`, such as
`(name: Some("London"), latitude: 51.51, longitude: -0.13, source:
Some("open-meteo"), area: Outside)`. `source` is the place's weather source:
`None`, or no field, for `Default`, `Some("nws")` for US NWS and
`Some("open-meteo")` for Open-Meteo. `area` is `Unknown`, `Inside` or
`Outside`: whether the place is inside the area of US NWS, as the applet
last learned it; leave it out, and the applet asks. `Default` gives a place
inside that area, in the United States, the forecast of US NWS, and a place
outside it the forecast of Open-Meteo; while the area is not known, the
applet first asks US NWS whether the place is inside it. Open-Meteo has no
alerts, so a place outside the United States has none. A place in the United
States whose source is Open-Meteo gets the alerts of US NWS while
`alerts_with_other_sources` is `true`.

`System` follows the desktop, as set in COSMIC Settings: the unit takes the
measurement locale of the session from Region & Language (°F for the
territory `US` or a locale with none, else °C), the clock takes the switch
"24-hour time" of COSMIC's panel clock at once, and the decimal mark takes
the numeric locale of the session. A new locale applies after the next
login.

## The About page

`About Sundog` in the popup's menu opens the About page. It shows the
version of Sundog, how it was packaged (Flatpak, a Debian package, or built
from source), its licence, the `Data sources` with the state of each (which
places use it and when it last answered), and links to the homepage, the
source code, the page to report a problem and the third-party notices.
`Copy details` copies the facts of the page as text, ready to paste into a
bug report.

## Theme and font

The panel icon and the popup follow the light or dark theme of COSMIC: the
icons come in a light and a dark version, and the popup takes the colours
of the theme.

The text is drawn in the font chosen in COSMIC Settings. Sundog brings no
font of its own, and sizes the panel and the popup to fit that font.

## Languages

Sundog's texts are in English, German, Spanish, French, Italian, Brazilian
Portuguese and Swedish. The applet chooses the language once, at start, from
the language of the session, as Region & Language in COSMIC Settings sets
it; a language that Sundog does not have gives English, and a text that a
translation lacks shows in English. A change of the session's language
applies at the next start of the applet. The translations other than
English are machine-assisted; corrections are welcome.

A new language is one catalog file, `<tag>/sundog.ftl` in the catalog folder
at the top of the source tree, where `<tag>` is the language tag, such as
`nl` or `pt-PT`, and needs no change of code: the build takes in every
catalog of that folder. Start from the English catalog, `en/sundog.ftl` in
the same folder, and translate its messages.

## Build

The build needs Rust (the version in `rust-toolchain.toml`, which rustup
installs on its own), git, python3, pkg-config, the development files of
xkbcommon, and `appstreamcli`, with which the tests check the AppStream
file of the app. On Debian: `apt install git python3 pkg-config
libxkbcommon-dev appstream`.

    make check        # format, lints, tests, licence check
    make sway-check   # start the applet in a headless sway and check it stays up
    make flatpak      # build the Flatpak bundle and start it in a headless sway

A first build compiles libcosmic and takes about ten minutes. `make flatpak`
also needs `flatpak` and `flatpak-builder`; it downloads the runtimes from
Flathub the first time and keeps them, with the builder's files, under
`~/.cache/jig/sundog/`, apart from your own Flatpak installation. The bundle
is `target/flatpak/sundog.flatpak`.

The last stage of `make check` also looks for a terms file that only the
project's own setup has, and stops without it. In a clone of your own, run
`CI=true make check`, as the CI workflow does: that stage then checks
everything but those terms.

A release uses four more targets. `make version-bump VERSION=X.Y.Z` sets the
version in `Cargo.toml`, `Cargo.lock` and `VERSION`, and for a version with no
label such as `-dev` also writes the version and the day's date into the
`releases` element of the metainfo file. `make package` builds the
bundle and copies it to `dist/sundog-<version>.flatpak`, and `make
package-check` installs that copy and starts it in a headless sway; `make
flatpak` runs both. `make source-archive` writes
`dist/sundog-<version>-source.tar.gz`, which holds the source and every crate
it is built from, so that it builds with no network: unpack it and run `make`
in its top folder.

Each release publishes that source archive, `sundog-<version>-source.tar.gz`,
beside the bundle on the release page. Unpacked, it builds and runs
`CI=true make check` with no network.

## Testing

`make sway-check` starts a headless sway and runs the applet in it five
times, for at least 10 s each: as it starts in the panel, with
`SUNDOG_OPEN=popup`, with `SUNDOG_OPEN=settings`, with `SUNDOG_OPEN=about`,
and last the edge run.
Every run has to keep the applet running and show its window without a
frame; after the first 10 s the check looks again every 0.2 s, for up to 30 s
more, so that a slow machine does not fail an applet that works. The runs
with `SUNDOG_OPEN` also have to log that the popup reached the screen,
on the forecast page, the settings page and the About page. The edge run
gives the headless seat a pointer and presses the panel button at the middle
of its top, left, right and bottom edge: each press has to open the popup,
and the applet must neither ask to resize its window nor turn the pointer
into a resize arrow, which a resize border around the button would do.
`tools/sway-check.sh --from-disk` runs the applet three more times, with
saved answers. The first starts with the Denver place and a saved forecast,
and has to show the saved temperature before any request. The second starts
with a place in Dallas and a saved severe alert, and has to show the alert
mark blinking on the panel, since nobody has seen the alert yet. The third
starts with the same alert and `SUNDOG_OPEN=popup`, and has to show the
alert first in the popup and the mark steady, since opening the popup marks
the alert as viewed. Every run uses new,
empty folders, so the check reads no settings of yours and makes no request
to the weather service. Last, it tests the check itself: the check has to
fail for an applet that exits at start, never shows a window, has a frame
around its window, does not show the saved forecast or the saved alert, shows
the saved alert as viewed before the popup opened or still unviewed after it
opened, ignores `SUNDOG_OPEN`,
exits after the popup opened, opens the settings page when asked for the
About page, exits after the About page opened, does not open the popup at an
edge, or asks to resize its window there.

`make flatpak` runs these runs through `flatpak run`, the runs with saved
answers among them, and `flatpak run` gets `SUNDOG_OPEN` as its `--env=`
option. It skips the edge run with
a line that says so: the pointer helper is built in the source tree and is
not in the bundle, whose window comes from the same code.

`SUNDOG_OPEN` is a test aid. Set to `popup`, `settings` or `about` when the
applet starts, it opens the popup by itself on the forecast page, the
settings page or the About page, once the panel window is shown, since a
headless sway has no pointer of its own to click the applet with. Any other
value is ignored.

## Credits

The forecast of a place whose source is Open-Meteo is
[weather data by Open-Meteo.com](https://open-meteo.com/), under the licence
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Sundog converts
the units of the values and rounds them. The models and national weather
services that Open-Meteo draws on are listed at
[open-meteo.com/en/licence](https://open-meteo.com/en/licence). Sundog uses
Open-Meteo's free API, which is for non-commercial use: Sundog is free, with
no advertisements and no subscriptions. The forecast and the alerts of a
place whose source is US NWS are data from the
[U.S. National Weather Service](https://www.weather.gov/).

The place search uses the
[Open-Meteo geocoding API](https://open-meteo.com/), with location data from
[GeoNames](https://www.geonames.org/), under the licence
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The settings page
shows the same credit, as plain text, under the search field, and the About
page names both sources of data, the forecast's and the place search's, with
the state of each.

## Licence

MIT, in `LICENSE`. The licences of the libraries the applet is built from are
in `THIRD-PARTY.md`, which ends with the credit of the weather and place data
and the text of the licence CC BY 4.0; the bundle carries both files in
`/app/share/licenses/io.github.elalonde.sundog/`. `THIRD-PARTY-NOTICES` holds
the same text under the name that a release publishes, and `SOURCE-OFFER`
says where to get the source of those libraries.
