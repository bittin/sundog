//! The user's settings: the place, the unit, the refresh interval and how
//! the panel tells of an active alert.
//!
//! The settings live where every COSMIC application keeps its own, one file
//! per key under `~/.config/cosmic/<app ID>/v<version>/`, each holding one
//! RON value. cosmic-config finds that folder and watches it; the keys are
//! read here, so that a missing or broken file takes its default instead of
//! a value from the folder of an older version, whose keys may have meant
//! something else.

use std::path::Path;
use std::sync::Mutex;

use cosmic::cosmic_config::{self, ConfigSet, CosmicConfigEntry};

use crate::provider::Place;
use crate::units::Unit;

/// The version of the settings' layout. It goes up only when a key changes
/// its type or meaning; a new key with a default does not raise it. The
/// values of an older version are never read.
pub const VERSION: u64 = 1;

/// The refresh interval that a missing or broken key gives.
pub const DEFAULT_REFRESH_MINUTES: u32 = 15;

/// The names of the keys, which are also the names of their files.
pub const KEYS: [&str; 6] = [
    "latitude",
    "longitude",
    "unit",
    "refresh_minutes",
    "place_name",
    "alert_mark",
];

/// How the panel button tells of an active weather alert: by a "!" badge
/// on its weather icon that blinks slowly until the user has read every
/// active alert, by the badge alone, or not at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AlertMark {
    /// The badge shows for 5 s and goes for 5 s while an active alert has
    /// not been read, and stays once all of them have; a blink is hard to
    /// miss, and a steady badge still says that an alert is active.
    #[default]
    SlowBlink,
    /// The badge stays for as long as an alert is active.
    Steady,
    /// No badge; the tooltip and the popup still show the alerts.
    Off,
}

/// The settings as read. Each field holds the value of its file, or the
/// default when the file is missing or does not read.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub unit: Unit,
    /// The interval as written; the refresh holds it to its bounds.
    pub refresh_minutes: u32,
    /// The name of the place that the place search chose; none for
    /// coordinates typed by hand. It means something only with the place
    /// it was chosen with, so `place_name` gives it only while a place is
    /// set.
    pub place_name: Option<String>,
    pub alert_mark: AlertMark,
}

impl Default for Settings {
    /// No place, since there is no place that suits everyone; Fahrenheit,
    /// since the one weather service of this version covers the USA.
    fn default() -> Settings {
        Settings {
            latitude: None,
            longitude: None,
            unit: Unit::Fahrenheit,
            refresh_minutes: DEFAULT_REFRESH_MINUTES,
            place_name: None,
            alert_mark: AlertMark::default(),
        }
    }
}

impl Settings {
    /// The place to show the weather for, when both coordinates are set,
    /// finite and on the globe. Any other pair gives no place at all, so
    /// that a typing mistake never sends a request for the wrong spot.
    pub fn place(&self) -> Option<Place> {
        let (latitude, longitude) = self.coordinates()?;
        Some(Place::new(latitude, longitude))
    }

    /// The latitude and longitude of the place as the settings hold them,
    /// not rounded as the requests are, under the same conditions as
    /// `place`. The sun and the moon are worked out from these.
    pub fn coordinates(&self) -> Option<(f64, f64)> {
        let latitude = self.latitude.filter(|l| l.is_finite() && l.abs() <= 90.0)?;
        let longitude = self
            .longitude
            .filter(|l| l.is_finite() && l.abs() <= 180.0)?;
        Some((latitude, longitude))
    }

    /// The name of the place, when a place is set and has one. Without a
    /// place a name left in the files is ignored.
    pub fn place_name(&self) -> Option<&str> {
        self.place().and(self.place_name.as_deref())
    }

    /// Reads every key from the folder of the current version. Gives the
    /// settings and one message for each key that took its default.
    pub fn read(folder: &Path) -> (Settings, Vec<String>) {
        let mut settings = Settings::default();
        let problems = KEYS
            .iter()
            .filter_map(|key| settings.read_key(folder, key).err())
            .collect();
        (settings, problems)
    }

    /// Reads one key into its field, or puts the field back to its default
    /// and says why.
    fn read_key(&mut self, folder: &Path, key: &str) -> Result<(), String> {
        let defaults = Settings::default();
        let text = std::fs::read_to_string(folder.join(key))
            .map_err(|e| format!("setting {key}: cannot be read ({e}); using its default"));
        let parsed = text.and_then(|text| {
            let problem =
                |e: ron::error::SpannedError| format!("setting {key}: {e}; using its default");
            match key {
                "latitude" => self.latitude = coordinate(&text).map_err(problem)?,
                "longitude" => self.longitude = coordinate(&text).map_err(problem)?,
                "unit" => self.unit = ron::from_str(&text).map_err(problem)?,
                "refresh_minutes" => {
                    self.refresh_minutes = ron::from_str(&text).map_err(problem)?
                }
                "place_name" => self.place_name = ron::from_str(&text).map_err(problem)?,
                "alert_mark" => self.alert_mark = ron::from_str(&text).map_err(problem)?,
                _ => {}
            }
            Ok(())
        });
        if parsed.is_err() {
            match key {
                "latitude" => self.latitude = defaults.latitude,
                "longitude" => self.longitude = defaults.longitude,
                "unit" => self.unit = defaults.unit,
                "refresh_minutes" => self.refresh_minutes = defaults.refresh_minutes,
                "place_name" => self.place_name = defaults.place_name,
                "alert_mark" => self.alert_mark = defaults.alert_mark,
                _ => {}
            }
        }
        parsed
    }
}

/// A coordinate file holds `Some(<number>)` or `None`, as cosmic-config
/// writes an optional value, or a bare number, as a person writes it by
/// hand.
fn coordinate(text: &str) -> Result<Option<f64>, ron::error::SpannedError> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(text)
}

/// The folder of the settings of the current version, as cosmic-config
/// names it.
fn folder(config: &cosmic_config::Config) -> Option<&Path> {
    config.user_path()
}

/// Prints the messages of the keys that took their default.
fn log_problems(problems: &[String]) {
    for problem in problems {
        crate::log(problem);
    }
}

/// The messages of the first full reading of the settings, until a second
/// reading has found the same ones. At start the settings are read twice,
/// once by `read_at_start` and once when the watcher starts, in either
/// order; the second reading of the same files logs nothing, so that each
/// key that took its default gives one line.
static FIRST_PROBLEMS: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// Logs the messages of a full reading, unless they are those of the
/// reading just before it at start.
fn log_full_reading(problems: Vec<String>) {
    let mut first = FIRST_PROBLEMS.lock().unwrap_or_else(|e| e.into_inner());
    match first.take() {
        Some(earlier) if earlier == problems => {}
        _ => {
            log_problems(&problems);
            *first = Some(problems);
        }
    }
}

/// The settings at start, read once without waiting for cosmic-config's
/// watcher. The watcher hands over its first reading only once it watches
/// the folder, and when it cannot (a config folder that cannot be made, no
/// inotify watch left) it ends with no message at all, which would leave
/// the panel waiting for ever. With no config folder the defaults hold,
/// since there are then no files to read. A watcher that cannot start gives
/// one line, since later changes of the files are then not seen.
pub fn read_at_start() -> Settings {
    let config = cosmic_config::Config::new(crate::applet::APP_ID, VERSION);
    if let Ok(config) = &config
        && config.watch(|_, _| {}).is_err()
    {
        crate::log("settings: the folder cannot be watched; changes show after a restart");
    }
    settings_at_start(config)
}

/// The settings at start from cosmic-config's handle of the folder, or the
/// defaults with one line when there is none.
fn settings_at_start(config: Result<cosmic_config::Config, cosmic_config::Error>) -> Settings {
    match config {
        Ok(config) => Settings::get_entry(&config).unwrap_or_else(|(_, settings)| settings),
        Err(e) => {
            crate::log(&format!(
                "settings: no config folder ({e:?}); using the defaults"
            ));
            Settings::default()
        }
    }
}

/// The folder that the applet writes its settings to.
#[derive(Clone, Debug)]
pub enum Folder {
    /// The account's own, where cosmic-config puts it. The tests never
    /// make it, so that no test writes the settings of the account that
    /// runs it.
    #[cfg_attr(test, allow(dead_code))]
    Account,
    /// The settings under another config root, for the tests.
    #[cfg(test)]
    Root(std::path::PathBuf),
}

impl Folder {
    fn open(&self) -> Result<cosmic_config::Config, cosmic_config::Error> {
        match self {
            Folder::Account => cosmic_config::Config::new(crate::applet::APP_ID, VERSION),
            #[cfg(test)]
            Folder::Root(root) => cosmic_config::Config::with_custom_path(
                crate::applet::APP_ID,
                VERSION,
                root.clone(),
            ),
        }
    }
}

/// A new place, to be written to the settings. The three keys go in one
/// transaction, so that the watcher of the settings, here or in another
/// process, never reads the new latitude with the old longitude or the old
/// name: those are places the user never chose.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceWrite {
    pub latitude: f64,
    pub longitude: f64,
    /// The name of the place, or none for coordinates typed by hand. It is
    /// written as `None` rather than left alone, since cosmic-config cannot
    /// remove a key and an old name would stay with the new place.
    pub place_name: Option<String>,
}

impl PlaceWrite {
    /// Writes the place. This touches the disk, so the applet runs it off
    /// its update. A write that fails leaves the files as they were and
    /// gives one log line; the applet keeps the place it applied, and a
    /// later start reads the old one from the files.
    pub fn run(&self, folder: &Folder) {
        self.write_to(folder.open());
    }

    /// Writes the place to the settings that `opened` gives: three `set`
    /// calls on one transaction, and one commit.
    fn write_to(&self, opened: Result<impl Transactions, cosmic_config::Error>) {
        let written = opened.and_then(|config| {
            let transaction = config.transaction();
            self.set_keys(&transaction)?;
            config.commit(transaction)
        });
        if let Err(e) = written {
            crate::log(&format!(
                "settings: the place was not saved; the transaction of latitude, longitude and place_name failed ({e})"
            ));
        }
    }

    /// The three `set` calls of the place, on one transaction.
    fn set_keys(&self, transaction: &impl ConfigSet) -> Result<(), cosmic_config::Error> {
        transaction.set("latitude", Some(self.latitude))?;
        transaction.set("longitude", Some(self.longitude))?;
        transaction.set("place_name", &self.place_name)
    }
}

/// Settings that take their changes in transactions: the `set` calls on
/// a transaction are written only by its commit, all together. It stands
/// between a write of the place and cosmic-config, so that the tests can
/// see the transaction and its commit and not only the files.
trait Transactions {
    type Transaction<'a>: ConfigSet
    where
        Self: 'a;

    /// Starts a transaction, which writes nothing until it is committed.
    fn transaction(&self) -> Self::Transaction<'_>;

    /// Writes every `set` call of the transaction.
    fn commit(&self, transaction: Self::Transaction<'_>) -> Result<(), cosmic_config::Error>;
}

impl Transactions for cosmic_config::Config {
    type Transaction<'a> = cosmic_config::ConfigTransaction<'a>;

    fn transaction(&self) -> Self::Transaction<'_> {
        cosmic_config::Config::transaction(self)
    }

    fn commit(&self, transaction: Self::Transaction<'_>) -> Result<(), cosmic_config::Error> {
        transaction.commit()
    }
}

/// A setting other than the place, to be written to the settings. Each is
/// one key on its own, so it needs no transaction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyWrite {
    Unit(Unit),
    RefreshMinutes(u32),
}

impl KeyWrite {
    /// The key that is written, which is also the name of its file.
    pub fn key(self) -> &'static str {
        match self {
            KeyWrite::Unit(_) => "unit",
            KeyWrite::RefreshMinutes(_) => "refresh_minutes",
        }
    }

    /// Writes the key. As with a place, this touches the disk, so the
    /// applet runs it off its update, and a write that fails gives one log
    /// line and leaves the value the applet applied.
    pub fn run(self, folder: &Folder) {
        let written = folder.open().and_then(|config| match self {
            KeyWrite::Unit(unit) => config.set(self.key(), unit),
            KeyWrite::RefreshMinutes(minutes) => config.set(self.key(), minutes),
        });
        if let Err(e) = written {
            crate::log(&format!(
                "settings: {key} was not saved; writing the key {key} failed ({e})",
                key = self.key()
            ));
        }
    }
}

/// Lets cosmic-config's watcher hand the applet new settings. The reading
/// itself is the one above, done on the watcher's task, never in the
/// applet's update or view.
impl CosmicConfigEntry for Settings {
    const VERSION: u64 = VERSION;

    fn write_entry(&self, config: &cosmic_config::Config) -> Result<(), cosmic_config::Error> {
        let transaction = config.transaction();
        transaction.set("latitude", self.latitude)?;
        transaction.set("longitude", self.longitude)?;
        transaction.set("unit", self.unit)?;
        transaction.set("refresh_minutes", self.refresh_minutes)?;
        transaction.set("place_name", &self.place_name)?;
        transaction.set("alert_mark", self.alert_mark)?;
        transaction.commit()
    }

    fn get_entry(
        config: &cosmic_config::Config,
    ) -> Result<Settings, (Vec<cosmic_config::Error>, Settings)> {
        let Some(folder) = folder(config) else {
            crate::log("settings: no config folder; using the defaults");
            return Ok(Settings::default());
        };
        let (settings, problems) = Settings::read(folder);
        log_full_reading(problems);
        Ok(settings)
    }

    fn update_keys<T: AsRef<str>>(
        &mut self,
        config: &cosmic_config::Config,
        changed_keys: &[T],
    ) -> (Vec<cosmic_config::Error>, Vec<&'static str>) {
        let Some(folder) = folder(config) else {
            return (Vec::new(), Vec::new());
        };
        let mut changed = Vec::new();
        for key in KEYS {
            if changed_keys.iter().any(|k| k.as_ref() == key) {
                let before = self.clone();
                if let Err(problem) = self.read_key(folder, key) {
                    crate::log(&problem);
                }
                if *self != before {
                    changed.push(key);
                }
            }
        }
        (Vec::new(), changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch;
    use std::sync::Arc;

    /// The settings folder that cosmic-config gives for this applet under a
    /// made-up config root.
    fn config_in(root: &Path) -> cosmic_config::Config {
        cosmic_config::Config::with_custom_path(crate::applet::APP_ID, VERSION, root.to_owned())
            .unwrap()
    }

    // With a config root under target/, the settings live in the applet's
    // folder of version 1. With no key files every key takes its default:
    // no place, Fahrenheit and 15 minutes, with one message per key.
    #[test]
    fn missing_keys_take_their_defaults_in_the_folder_of_version_1() {
        let root = scratch("config-defaults");
        let config = config_in(&root);
        let folder = folder(&config).unwrap();
        assert_eq!(folder, root.join("cosmic/io.github.elalonde.sundog/v1"));

        let (settings, problems) = Settings::read(folder);
        assert_eq!(settings.latitude, None);
        assert_eq!(settings.longitude, None);
        assert_eq!(settings.unit, Unit::Fahrenheit);
        assert_eq!(settings.refresh_minutes, 15);
        assert_eq!(settings.place(), None);
        assert_eq!(settings.place_name, None);
        assert_eq!(settings.alert_mark, AlertMark::SlowBlink);
        assert_eq!(problems.len(), 6);
        assert_eq!(Settings::get_entry(&config).unwrap(), Settings::default());
    }

    // The reading at start needs no watcher: from a folder that holds a
    // place and a unit it gives them, and with no config folder at all it
    // gives the defaults, so that the applet starts either way.
    #[test]
    fn the_settings_at_start_are_read_without_the_watcher() {
        let root = scratch("config-start");
        let config = config_in(&root);
        let folder = folder(&config).unwrap().to_owned();
        std::fs::write(folder.join("latitude"), "Some(39.74)").unwrap();
        std::fs::write(folder.join("longitude"), "Some(-104.99)").unwrap();
        std::fs::write(folder.join("unit"), "Celsius").unwrap();
        let settings = settings_at_start(Ok(config));
        assert_eq!(settings.place().unwrap().text, "39.74,-104.99");
        assert_eq!(settings.unit, Unit::Celsius);

        let none = settings_at_start(Err(cosmic_config::Error::NoConfigDirectory));
        assert_eq!(none, Settings::default());
    }

    // Key files written as cosmic-config writes them read back to their
    // values, and a pair of coordinates in range gives the place.
    #[test]
    fn written_keys_read_back_and_give_the_place() {
        let root = scratch("config-written");
        let config = config_in(&root);
        let written = Settings {
            latitude: Some(39.7392),
            longitude: Some(-104.9903),
            unit: Unit::Celsius,
            refresh_minutes: 30,
            place_name: Some("Denver, Colorado, United States".to_owned()),
            alert_mark: AlertMark::Off,
        };
        written.write_entry(&config).unwrap();
        let (settings, problems) = Settings::read(folder(&config).unwrap());
        assert_eq!(settings, written);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(settings.place().unwrap().text, "39.74,-104.99");
    }

    // A latitude beyond 90 degrees, or a coordinate that is not finite,
    // leaves the applet with no place, though the files themselves read.
    #[test]
    fn a_coordinate_off_the_globe_gives_no_place() {
        let root = scratch("config-range");
        let folder = root.join("v1");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("longitude"), "Some(-104.99)").unwrap();
        for latitude in ["Some(90.5)", "Some(-91.0)", "Some(inf)", "Some(NaN)"] {
            std::fs::write(folder.join("latitude"), latitude).unwrap();
            let (settings, _) = Settings::read(&folder);
            assert!(settings.latitude.is_some(), "{latitude}");
            assert_eq!(settings.place(), None, "{latitude}");
        }
        std::fs::write(folder.join("latitude"), "Some(-90.0)").unwrap();
        assert!(Settings::read(&folder).0.place().is_some());
        std::fs::write(folder.join("longitude"), "Some(180.01)").unwrap();
        assert_eq!(Settings::read(&folder).0.place(), None);
    }

    // A key file that does not read as its type takes the default of that
    // key alone, with one message that names it; the other keys keep their
    // values. A bare number is read as a set coordinate.
    #[test]
    fn a_broken_key_file_takes_its_default_alone() {
        let root = scratch("config-broken");
        let folder = root.join("v1");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("latitude"), "39.74").unwrap();
        std::fs::write(folder.join("longitude"), "None").unwrap();
        std::fs::write(folder.join("unit"), "Kelvin").unwrap();
        std::fs::write(folder.join("refresh_minutes"), "-5").unwrap();
        std::fs::write(folder.join("place_name"), "None").unwrap();
        std::fs::write(folder.join("alert_mark"), "Steady").unwrap();
        let (settings, problems) = Settings::read(&folder);
        assert_eq!(settings.latitude, Some(39.74));
        assert_eq!(settings.longitude, None);
        assert_eq!(settings.unit, Unit::Fahrenheit);
        assert_eq!(settings.refresh_minutes, 15);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].starts_with("setting unit:"), "{problems:?}");
        assert!(problems[1].starts_with("setting refresh_minutes:"));
    }

    // A name written with a place reads back with it; the same name with
    // no place set is ignored, and a file of `None` reads as no name.
    #[test]
    fn the_place_name_counts_only_with_a_place() {
        let root = scratch("config-place-name");
        let folder = root.join("v1");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("place_name"), r#"Some("Leadville, Colorado")"#).unwrap();
        let (settings, _) = Settings::read(&folder);
        assert_eq!(settings.place_name(), None);
        std::fs::write(folder.join("latitude"), "Some(39.25)").unwrap();
        std::fs::write(folder.join("longitude"), "Some(-106.29)").unwrap();
        let (settings, _) = Settings::read(&folder);
        assert_eq!(settings.place_name(), Some("Leadville, Colorado"));
        std::fs::write(folder.join("place_name"), "None").unwrap();
        let (settings, problems) = Settings::read(&folder);
        assert_eq!(settings.place_name(), None);
        assert!(problems.iter().all(|p| !p.contains("place_name")));
    }

    // The key of the place's name came after the first settings, and a key
    // with a default keeps the layout's version: the settings still live
    // in the folder of version 1, where a place written before the name
    // existed still reads. With a place set, a missing name file and a
    // file of `None` both read as no name, and a broken file takes the
    // default with one message that names the key.
    #[test]
    fn the_place_name_reads_in_the_folder_of_version_1() {
        assert_eq!(VERSION, 1);
        let root = scratch("config-place-name-v1");
        let config = config_in(&root);
        let folder = folder(&config).unwrap().to_owned();
        assert_eq!(folder, root.join("cosmic/io.github.elalonde.sundog/v1"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("latitude"), "Some(39.25)").unwrap();
        std::fs::write(folder.join("longitude"), "Some(-106.29)").unwrap();

        let (settings, problems) = Settings::read(&folder);
        assert_eq!(settings.place().unwrap().text, "39.25,-106.29");
        assert_eq!(settings.place_name(), None);
        assert!(
            problems
                .iter()
                .any(|p| p.starts_with("setting place_name:"))
        );

        // The file's text, the name it gives, and whether it is broken.
        for (text, name, broken) in [
            ("None", None, false),
            (
                r#"Some("Leadville, Colorado")"#,
                Some("Leadville, Colorado"),
                false,
            ),
            (r#"Some("Leadville"#, None, true),
            ("Leadville", None, true),
        ] {
            std::fs::write(folder.join("place_name"), text).unwrap();
            let (settings, problems) = Settings::read(&folder);
            assert_eq!(settings.place_name(), name, "{text}");
            let named = problems.iter().filter(|p| p.contains("place_name")).count();
            assert_eq!(named, usize::from(broken), "{text}: {problems:?}");
        }
    }

    /// A stand-in for the settings that keeps, in order, each transaction
    /// it starts, each `set` call with what it was made on, and each
    /// commit.
    #[derive(Clone, Default)]
    struct Recorded(Arc<Mutex<Vec<String>>>);

    impl Recorded {
        fn note(&self, event: String) {
            self.0.lock().unwrap().push(event);
        }
    }

    /// A transaction of the stand-in.
    struct RecordedTransaction<'a>(&'a Recorded);

    impl ConfigSet for RecordedTransaction<'_> {
        fn set<T: serde::Serialize>(
            &self,
            key: &str,
            value: T,
        ) -> Result<(), cosmic_config::Error> {
            let text = ron::to_string(&value).unwrap();
            self.0.note(format!("set {key} {text}"));
            Ok(())
        }
    }

    // A `set` on the settings themselves, as cosmic-config's `Config`
    // allows, is written at once on its own, outside any transaction.
    impl ConfigSet for Recorded {
        fn set<T: serde::Serialize>(
            &self,
            key: &str,
            value: T,
        ) -> Result<(), cosmic_config::Error> {
            let text = ron::to_string(&value).unwrap();
            self.note(format!("set alone {key} {text}"));
            Ok(())
        }
    }

    impl Transactions for Recorded {
        type Transaction<'a> = RecordedTransaction<'a>;

        fn transaction(&self) -> RecordedTransaction<'_> {
            self.note("transaction".to_owned());
            RecordedTransaction(self)
        }

        fn commit(&self, _: RecordedTransaction<'_>) -> Result<(), cosmic_config::Error> {
            self.note("commit".to_owned());
            Ok(())
        }
    }

    // A chosen place is written as one transaction with three `set` calls,
    // the coordinates with all their decimals and the name, and one
    // commit, with no key written on its own; written for real, the three
    // files read back as that place and name.
    #[test]
    fn a_new_place_is_three_keys_of_one_transaction() {
        let write = PlaceWrite {
            latitude: 39.73915,
            longitude: -104.9847,
            place_name: Some("Denver, Colorado, United States".to_owned()),
        };
        let recorded = Recorded::default();
        write.write_to(Ok(recorded.clone()));
        assert_eq!(
            *recorded.0.lock().unwrap(),
            [
                "transaction",
                "set latitude Some(39.73915)",
                "set longitude Some(-104.9847)",
                r#"set place_name Some("Denver, Colorado, United States")"#,
                "commit",
            ]
        );

        let root = scratch("config-place-write");
        write.run(&Folder::Root(root.clone()));
        let config = config_in(&root);
        let (settings, _) = Settings::read(folder(&config).unwrap());
        assert_eq!(settings.latitude, Some(39.73915));
        assert_eq!(settings.longitude, Some(-104.9847));
        assert_eq!(
            settings.place_name(),
            Some("Denver, Colorado, United States")
        );
    }

    // The key `alert_mark` lives in the applet's folder of version 1, which
    // a new key with a default leaves as it is. With no file it is
    // `SlowBlink`; each of the three values reads as written; a file that
    // does not read gives the default with one log line; and a new value
    // written while the applet runs is read again and reported as changed,
    // so that it applies with no restart.
    #[test]
    fn the_alert_mark_key_reads_each_value_and_defaults_to_the_slow_blink() {
        assert_eq!(VERSION, 1);
        let root = scratch("config-alert-mark");
        let config = config_in(&root);
        let folder = folder(&config).unwrap().to_owned();
        assert_eq!(folder, root.join("cosmic/io.github.elalonde.sundog/v1"));
        assert_eq!(Settings::default().alert_mark, AlertMark::SlowBlink);
        let (settings, _) = Settings::read(&folder);
        assert_eq!(settings.alert_mark, AlertMark::SlowBlink);

        for (text, value) in [
            ("SlowBlink", AlertMark::SlowBlink),
            ("Steady", AlertMark::Steady),
            ("Off", AlertMark::Off),
        ] {
            std::fs::write(folder.join("alert_mark"), text).unwrap();
            let (settings, problems) = Settings::read(&folder);
            assert_eq!(settings.alert_mark, value, "{text}");
            assert!(
                problems
                    .iter()
                    .all(|p| !p.starts_with("setting alert_mark")),
                "{text}: {problems:?}"
            );
        }

        let mut settings = Settings::read(&folder).0;
        std::fs::write(folder.join("alert_mark"), "Steady").unwrap();
        let (_, changed) = settings.update_keys(&config, &["alert_mark"]);
        assert_eq!(changed, ["alert_mark"]);
        assert_eq!(settings.alert_mark, AlertMark::Steady);

        std::fs::write(folder.join("alert_mark"), "Blinking").unwrap();
        crate::take_logged();
        let (_, changed) = settings.update_keys(&config, &["alert_mark"]);
        let logged = crate::take_logged();
        assert_eq!(changed, ["alert_mark"]);
        assert_eq!(settings.alert_mark, AlertMark::SlowBlink);
        assert_eq!(logged.len(), 1, "{logged:?}");
        assert!(logged[0].starts_with("setting alert_mark:"), "{logged:?}");
    }

    // A changed key file is read again on its own: a new unit is reported
    // as the one changed key, and a key file that breaks goes back to its
    // default rather than keeping its old value.
    #[test]
    fn a_changed_key_is_read_again_and_reported() {
        let root = scratch("config-update");
        let config = config_in(&root);
        let folder = folder(&config).unwrap().to_owned();
        std::fs::write(folder.join("unit"), "Celsius").unwrap();
        let mut settings = Settings::get_entry(&config).unwrap();
        assert_eq!(settings.unit, Unit::Celsius);

        std::fs::write(folder.join("unit"), "Fahrenheit").unwrap();
        let (_, changed) = settings.update_keys(&config, &["unit", "unknown"]);
        assert_eq!(changed, ["unit"]);
        assert_eq!(settings.unit, Unit::Fahrenheit);

        std::fs::write(folder.join("refresh_minutes"), "30").unwrap();
        settings.update_keys(&config, &["refresh_minutes"]);
        assert_eq!(settings.refresh_minutes, 30);
        std::fs::write(folder.join("refresh_minutes"), "thirty").unwrap();
        let (_, changed) = settings.update_keys(&config, &["refresh_minutes"]);
        assert_eq!(changed, ["refresh_minutes"]);
        assert_eq!(settings.refresh_minutes, 15);
    }
}
