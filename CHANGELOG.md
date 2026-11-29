# Changes

The changes of each release of sundog, the newest first.

## 0.2.0

What changed: the applet is now named sundog in Add applet and in COSMIC
Settings, with the sun pup as its app icon. The panel and the popup use
sundog's own icons, one for each kind of weather that the National Weather
Service reports, graupel among them, in a light and a dark version; weather
of two kinds, such as snow and sleet, shows both. The icon of the current
conditions follows the time of day at the place, with a sunrise, a day, a
sunset and a night version; at night a clear or partly cloudy sky shows the
moon in its phase while the moon is above the horizon, with stars on a
clear night and clouds over part of the moon on a partly cloudy one. The
times of the sun and the phase of the moon are computed on the device, with
no request. The tooltip gives a brief forecast that names what the icon
shows, the temperature and the next period. An active alert now puts a "!"
in the colour of its level in the corner of the panel icon, which by
default blinks slowly, every 5 seconds, until the alert's full statement
has been opened, and blinks again when the National Weather Service
updates or replaces the alert; the opened alerts are kept across a
restart. The new setting "Alert
mark on the panel" chooses a slow blink, a steady mark or none. The popup
now shows, from the top, the alerts, each with one line that says what it
is and a click that opens its full statement in place; the current
conditions, whose click opens the next 24 hours; and a row of 5 days with
icon, high and low, whose click opens the text forecast of each day and
night. It ends with the entries Settings and About sundog. The settings
page holds My places, to add, remove and choose the current place, and
typed coordinates also take the forms 48.26°N 113.91°W, 48.26N 113.91W and
48.26, -113.91. The unit, the clock and the decimal mark start at System
settings and follow COSMIC Settings until a value is chosen. The About page
names the version, the sources of the data with the state of each, and the
links of the project, and copies these details on request.

Files and formats: the settings folder
~/.config/cosmic/io.github.elalonde.sundog/v1/ has the new files places,
for My places, clock, decimal_mark and alert_mark, and unit takes the new
value System, which is now its default. The applet keeps the alerts whose
statement was opened in viewed-alerts.json, in its cache folder beside the
saved answers, and it can be removed at any time; the alerts then blink
again. The release adds the AppStream metainfo file
io.github.elalonde.sundog.metainfo.xml, with which a software centre lists
the applet under its name, and the bundle sundog-0.2.0.flatpak and the
source archive sundog-0.2.0-source.tar.gz.

Migration: none needed. The settings of 0.1 are read as they are, since the
settings folder keeps its version 1; a setting that 0.1 never wrote now
starts at its new default, so a unit that was never chosen follows COSMIC
Settings.

Requested by: the maintainer, from his look at 0.1.

Units: 14 minor, 11 patch, 48 none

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

Units: 17 minor, 5 patch, 29 none
