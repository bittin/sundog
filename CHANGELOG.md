# Changes

The changes of each release of sundog, the newest first.

## 0.1.0

What changed: the first release of sundog, a weather applet for the COSMIC
panel, for places in the United States. The panel shows the current
temperature and an icon for the current weather of one place, with a mark
when the data is too old to trust, and a tooltip with the age of the data.
When the National Weather Service has an active alert for the place, the
panel shows a mark in the colour of the alert's level, and the tooltip
names the alert. A click opens a popup with the active alerts first, each
with its level, its start and end and its full text on request, then the
current conditions with the feels-like temperature, wind, humidity, chance
of rain and snow, the next 24 hours and the next 7 days. A settings page in
the popup sets the place, by name through the Open-Meteo geocoder or by
coordinates, the unit, Celsius or Fahrenheit, and how often the forecast is
fetched. The applet keeps the last forecast and alert answers on disk, shows
them at once after a restart, and recovers by itself after a suspend or the
loss of the network; nothing it does waits on the panel. The forecast and
the alerts come through a provider layer, so that another weather service
can be added later. The applet is installed as a Flatpak bundle.

Files and formats: the settings are files in
~/.config/cosmic/io.github.elalonde.sundog/v1/, one file per setting, which
the settings page writes. The saved forecast and alert answers are in the
applet's own cache folder, io.github.elalonde.sundog under the cache folder
of the user or of the Flatpak app, and can be removed at any time. The
release has the bundle sundog-0.1.0.flatpak, the source archive
sundog-0.1.0-source.tar.gz, which holds every crate it is built from and
builds with no network, and the files LICENSE, THIRD-PARTY-NOTICES and
SOURCE-OFFER.

Migration: none; this is the first release.

Requested by: the maintainer, as the first version of the applet.

Units: 17 minor, 5 patch, 27 none
