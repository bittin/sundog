//! The copy of the cache on disk, so that the panel has data at once after
//! a restart, before any request.
//!
//! The folder holds one file per kind of answer, `<provider>-<kind>.json`,
//! with the last answer of that kind that the provider marked for the disk.
//! A file is a JSON object with a format mark, a version, the place it
//! belongs to and the answer's body as it arrived. At start, a file is used
//! only when every one of those still fits; any other file is removed,
//! except the store of the alerts the user has read (`crate::viewed`). The
//! disk is never needed for a round: a file that cannot be written gives
//! one log line, and the applet goes on from memory.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use serde_json::Value;

use crate::cache::{Cached, DiskChange, Event, MemoryCache};
use crate::provider::{
    AlertList, AlertProvider, Forecast, Place, Provider, ProviderError, fetch, fetch_alerts,
};
use crate::time::{Time, parse_iso};

/// The format mark of a cache file, which tells it apart from any other
/// JSON file.
const FORMAT: &str = "sundog-cache";

/// The version of the file layout. A file of another version is not read.
const VERSION: u64 = 1;

/// A file older than this is not used: a forecast of a week ago tells
/// nothing about today.
const MAX_AGE_SECONDS: i64 = 7 * 86400;

/// A file from later than this ahead of now is not used: it was written
/// under a clock that was wrong, and its age cannot be known.
const MAX_AHEAD_SECONDS: i64 = 5 * 60;

/// The cache folder of the account, from the environment of the process.
/// Inside the Flatpak, `XDG_CACHE_HOME` is the app's own folder.
pub fn account_folder() -> Option<PathBuf> {
    cache_folder(
        std::env::var_os("XDG_CACHE_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

/// The cache folder for the values of `XDG_CACHE_HOME` and `HOME`:
/// `$XDG_CACHE_HOME/<app ID>/`, else `$HOME/.cache/<app ID>/`, else none.
/// A value that is not an absolute path counts as unset. For
/// `XDG_CACHE_HOME` the base directory rules ask for that; for `HOME`, an
/// empty or relative value would otherwise put the files under whatever
/// folder the process was started in.
pub fn cache_folder(xdg_cache_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    let absolute = |value: Option<&OsStr>| value.map(PathBuf::from).filter(|p| p.is_absolute());
    let base = absolute(xdg_cache_home).or_else(|| Some(absolute(home)?.join(".cache")))?;
    Some(base.join(crate::applet::APP_ID))
}

/// Removes one of the applet's files from the cache folder. A plain file
/// goes, and so does a symbolic link, the link itself and never the file
/// it points to. Any other entry of that name, such as a folder, a named
/// pipe or a socket, was not made by the applet, which never reads such an
/// entry either, so it stays and the removal fails with an error that the
/// caller logs. A name with no entry counts as removed.
pub fn remove_own_file(path: &Path) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    let kind = metadata.file_type();
    if !kind.is_file() && !kind.is_symlink() {
        return Err(io::Error::other("not a plain file, left in place"));
    }
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// One cache file, with its fields in the order in which they are written.
#[derive(Serialize)]
struct File<'a> {
    format: &'a str,
    version: u64,
    provider: &'a str,
    kind: &'a str,
    place: &'a str,
    url: &'a str,
    status: u16,
    fetched_at: String,
    fresh_until: String,
    body: &'a str,
}

/// The cache files of one provider in one folder.
#[derive(Clone, Debug)]
pub struct DiskCache {
    folder: PathBuf,
    provider: String,
    /// Held by each round while it decides to write and writes, and by
    /// the removal of every file, which every copy of the cache shares.
    /// So a removal comes after the writes of a round that had already
    /// decided to write, and a round that decides after the removal sees
    /// that it was abandoned and writes nothing.
    queue: std::sync::Arc<std::sync::Mutex<()>>,
}

impl DiskCache {
    /// The files of `provider`, named by its identity text, in `folder`,
    /// which is made when the first file is written.
    pub fn new(folder: PathBuf, provider: &str) -> DiskCache {
        DiskCache {
            folder,
            provider: provider.to_owned(),
            queue: Default::default(),
        }
    }

    /// Removes the file of each of `kinds`, after any write of a round
    /// that runs. The folder and every other file in it stay; a file that
    /// cannot be removed gives one log line.
    pub fn remove_kinds(&self, kinds: &[&str]) {
        let _queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        let removals: Vec<DiskChange> = kinds
            .iter()
            .map(|kind| DiskChange::Remove((*kind).to_owned()))
            .collect();
        // A place is only needed for a write.
        self.apply("", &removals);
    }

    /// The name of the file of one kind of answer of this provider.
    pub fn file_name(&self, kind: &str) -> String {
        format!("{}-{kind}.json", self.provider)
    }

    /// Reads the file of one kind of answer when it is still usable for
    /// `place` at `now`, and removes it, with one log line, when it is
    /// not. The other files of the folder are left as they are.
    pub fn load_kind(
        &self,
        kind: &str,
        place: &str,
        now: Time,
        reads_as: &dyn Fn(&str, &[u8]) -> bool,
    ) -> Option<Cached> {
        let name = self.file_name(kind);
        let path = self.folder.join(&name);
        if !path.is_file() {
            return None;
        }
        match self.read(&path, &name, place, now, reads_as) {
            Ok(cached) => Some(cached),
            Err(why) => {
                crate::log(&format!("cache file {name}: {why}; removed"));
                if let Err(e) = fs::remove_file(&path) {
                    crate::log(&format!("cache file {name}: cannot be removed ({e})"));
                }
                None
            }
        }
    }

    /// Makes the changes of a round for `place`, in order. A change that
    /// fails gives one log line and does not stop the others. Gives whether
    /// every change was made.
    pub fn apply(&self, place: &str, changes: &[DiskChange]) -> bool {
        let mut all_made = true;
        for change in changes {
            let (name, result) = match change {
                DiskChange::Write(cached) => {
                    let name = self.file_name(&cached.kind);
                    (name.clone(), self.write(&name, place, cached))
                }
                DiskChange::Remove(kind) => {
                    let name = self.file_name(kind);
                    let result = remove_own_file(&self.folder.join(&name));
                    (name, result)
                }
            };
            if let Err(e) = result {
                crate::log(&format!("cache file {name}: not changed ({e})"));
                all_made = false;
            }
        }
        all_made
    }

    /// Writes the file of one answer: first to a new file in the same
    /// folder, then renamed over the old one, so that a crash at any moment
    /// leaves either the old file or the new one, never half of one. The
    /// file is made readable by the user only, since it shows where the
    /// user is.
    fn write(&self, name: &str, place: &str, cached: &Cached) -> io::Result<()> {
        let body = std::str::from_utf8(&cached.body)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "body is not UTF-8"))?;
        let file = File {
            format: FORMAT,
            version: VERSION,
            provider: &self.provider,
            kind: &cached.kind,
            place,
            url: &cached.url,
            status: cached.status,
            fetched_at: cached.fetched_at.to_string(),
            fresh_until: cached.fresh_until.to_string(),
            body,
        };
        let mut text = serde_json::to_string_pretty(&file).map_err(io::Error::other)?;
        text.push('\n');

        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.folder)?;
        // The process ID keeps two applets, one in each of two panels, from
        // writing the same new file at once.
        let partial = self
            .folder
            .join(format!(".{name}.{}.partial", std::process::id()));
        let written = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&partial)
            .and_then(|mut f| {
                f.write_all(text.as_bytes())?;
                f.sync_all()
            })
            .and_then(|()| fs::rename(&partial, self.folder.join(name)));
        if written.is_err() {
            let _ = fs::remove_file(&partial);
        }
        written
    }

    /// Reads the files that are still usable for `place` at `now`, with the
    /// provider's check that each body reads as an answer of its kind.
    /// Every other file in the folder is removed, with one log line, so
    /// that a broken or outdated file is not read again at every start.
    #[cfg(test)]
    pub fn load(
        &self,
        place: &str,
        now: Time,
        reads_as: &dyn Fn(&str, &[u8]) -> bool,
    ) -> Vec<Cached> {
        self.load_leaving(place, now, reads_as, &[])
    }

    /// Reads the usable files as `load` does, but leaves the files named
    /// in `kept` as they are: those belong to another provider that the
    /// place still uses, and that provider reads them itself.
    pub fn load_leaving(
        &self,
        place: &str,
        now: Time,
        reads_as: &dyn Fn(&str, &[u8]) -> bool,
        kept: &[String],
    ) -> Vec<Cached> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
            Err(e) => {
                crate::log(&format!("cache folder: cannot be read ({e})"));
                return Vec::new();
            }
        };
        let mut usable = Vec::new();
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            // The store of the alerts the user has read lives in the same
            // folder, but it is no cache file and must survive the start.
            if entry.file_name() == crate::viewed::FILE_NAME {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if kept.contains(&name) {
                continue;
            }
            match self.read(&path, &name, place, now, reads_as) {
                Ok(cached) => usable.push(cached),
                Err(why) => {
                    crate::log(&format!("cache file {name}: {why}; removed"));
                    if let Err(e) = fs::remove_file(&path) {
                        crate::log(&format!("cache file {name}: cannot be removed ({e})"));
                    }
                }
            }
        }
        usable
    }

    /// Reads one file and says why it cannot be used, when it cannot.
    fn read(
        &self,
        path: &Path,
        name: &str,
        place: &str,
        now: Time,
        reads_as: &dyn Fn(&str, &[u8]) -> bool,
    ) -> Result<Cached, String> {
        let bytes = fs::read(path).map_err(|e| format!("cannot be read ({e})"))?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| "not JSON".to_owned())?;
        let text = |field: &str| {
            value
                .get(field)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("no text {field}"))
        };
        if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err("not a cache file".to_owned());
        }
        if value.get("version").and_then(Value::as_u64) != Some(VERSION) {
            return Err("another version".to_owned());
        }
        let provider = text("provider")?;
        let kind = text("kind")?;
        if provider != self.provider || name != format!("{provider}-{kind}.json") {
            return Err("provider or kind does not match the file name".to_owned());
        }
        if text("place")? != place {
            return Err("another place".to_owned());
        }
        if value.get("status").and_then(Value::as_u64) != Some(200) {
            return Err("not a successful answer".to_owned());
        }
        let fetched_at = utc(text("fetched_at")?).ok_or("fetched_at does not read")?;
        let fresh_until = utc(text("fresh_until")?).ok_or("fresh_until does not read")?;
        if now.seconds_since(fetched_at) > MAX_AGE_SECONDS {
            return Err("older than 7 days".to_owned());
        }
        if fetched_at.seconds_since(now) > MAX_AHEAD_SECONDS {
            return Err("fetched later than now".to_owned());
        }
        let body = text("body")?.as_bytes().to_vec();
        if !reads_as(kind, &body) {
            return Err("body does not read as its kind".to_owned());
        }
        Ok(Cached {
            url: text("url")?.to_owned(),
            kind: kind.to_owned(),
            status: 200,
            headers: Vec::new(),
            body,
            fetched_at,
            fresh_until,
        })
    }
}

/// A time in the one form that the files are written in,
/// `YYYY-MM-DDTHH:MM:SSZ`, and in no other.
fn utc(text: &str) -> Option<Time> {
    let time = parse_iso(text)?.time;
    (time.to_string() == text).then_some(time)
}

/// The start of the applet for a place: the usable files go into the
/// memory cache, and the provider makes a model from them alone when they
/// are enough, so that the panel shows data before any request.
pub fn load_at_start(
    provider: &dyn Provider,
    disk: Option<&DiskCache>,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
) -> Option<Forecast> {
    load_keeping(provider, disk, place, now, cache, &[])
}

/// The start as `load_at_start` makes it, which leaves the files named in
/// `kept` for another provider of the same place to read.
pub fn load_keeping(
    provider: &dyn Provider,
    disk: Option<&DiskCache>,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
    kept: &[String],
) -> Option<Forecast> {
    cache.set_place(&place.text);
    let disk = disk?;
    let reads_as = |kind: &str, body: &[u8]| provider.reads_as(kind, body);
    for answer in disk.load_leaving(&place.text, now, &reads_as, kept) {
        let place = &place.text;
        cache.step(Event::FileLoaded { place, answer });
    }
    provider.cached_model(place, now, cache)
}

/// The alert list of a place whose alerts come from `provider` while its
/// forecast comes from another one: the alert file of `provider` alone is
/// read at start into the memory cache, which already holds the place's
/// forecast answers, and gives the list when it is usable. An unusable
/// file is removed, as at every start.
pub fn lent_alerts_at_start(
    provider: &dyn Provider,
    disk: Option<&DiskCache>,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
) -> Option<AlertList> {
    let alerts = provider.alerts()?;
    let reads_as = |kind: &str, body: &[u8]| provider.reads_as(kind, body);
    // The place is named before the file is loaded, since a cache bound to
    // no place keeps nothing.
    cache.set_place(&place.text);
    if let Some(answer) = disk?.load_kind(alerts.alert_kind(), &place.text, now, &reads_as) {
        let place = &place.text;
        cache.step(Event::FileLoaded { place, answer });
    }
    alerts.cached_alerts(place, cache)
}

/// One round for a place: the provider's fetch, then the round's changes
/// to the disk. The round's result does not depend on the disk: a file
/// that cannot be written leaves the new answers in memory and the model
/// as it is. A round abandoned while it ran, because the place changed,
/// writes nothing, so that the files of the new place are never replaced
/// by the late answers of the old one.
pub fn round(
    provider: &dyn Provider,
    disk: Option<&DiskCache>,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
    abandoned: &AtomicBool,
) -> Result<Forecast, ProviderError> {
    let result = fetch(provider, place, now, cache);
    end_requests(disk, cache, abandoned);
    result
}

/// The alert list that the alert file read at start gives, when the
/// provider gives alerts and the file was usable. It is used fresh or not:
/// the first round asks again when it is no longer fresh.
pub fn alerts_at_start(
    provider: &dyn Provider,
    place: &Place,
    cache: &MemoryCache,
) -> Option<AlertList> {
    provider.alerts()?.cached_alerts(place, cache)
}

/// The alert request that ends a round, then its change to the disk, with
/// the same rules as `round`: the result does not depend on the disk, and
/// the request of a place that is no longer the configured one writes
/// nothing, so that a late answer never replaces the new place's file.
pub fn alerts_round(
    alerts: &dyn AlertProvider,
    disk: Option<&DiskCache>,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
    abandoned: &AtomicBool,
) -> Result<AlertList, ProviderError> {
    let result = fetch_alerts(alerts, place, now, cache);
    end_requests(disk, cache, abandoned);
    result
}

/// Ends the requests of a job: what the disk owes for them is taken from
/// the cache, with the place the cache is bound to, so that nothing passes
/// to the next job, and written unless the job was abandoned.
pub fn end_requests(disk: Option<&DiskCache>, cache: &mut MemoryCache, abandoned: &AtomicBool) {
    let journal = cache.end_requests();
    if let (Some(disk), Some(journal)) = (disk, journal) {
        let _queue = disk.queue.lock().unwrap_or_else(|e| e.into_inner());
        if !abandoned.load(Ordering::SeqCst) {
            disk.apply(&journal.place, &journal.changes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch;
    use std::os::unix::fs::PermissionsExt;

    const AT: Time = Time::from_unix(1_795_483_945);

    fn sample(kind: &str, body: &str) -> Cached {
        Cached {
            url: format!("https://example.com/{kind}"),
            kind: kind.to_owned(),
            status: 200,
            headers: vec![("date".to_owned(), "ignored".to_owned())],
            body: body.as_bytes().to_vec(),
            fetched_at: AT,
            fresh_until: AT.plus(3600),
        }
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    // A written file sits in a folder made for the user only, is readable
    // by the user only, and leaves no partial file behind; read back, it
    // gives the answer with its own times, and a removal takes it away.
    #[test]
    fn a_written_file_is_private_whole_and_reads_back() {
        let folder = scratch("disk-written").join("cache");
        let disk = DiskCache::new(folder.clone(), "sample");
        let cached = sample("daily", "{\"days\": [1, 2]}");
        assert!(disk.apply("1.00,2.00", &[DiskChange::Write(cached.clone())]));

        assert_eq!(mode(&folder), 0o700);
        let file = folder.join("sample-daily.json");
        assert_eq!(mode(&file), 0o600);
        let names: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["sample-daily.json"]);

        let read = disk.load("1.00,2.00", AT.plus(60), &|_, _| true);
        let mut expected = cached;
        expected.headers.clear();
        assert_eq!(read, [expected]);

        assert!(disk.apply("1.00,2.00", &[DiskChange::Remove("daily".to_owned())]));
        assert!(!file.exists());
        assert!(disk.apply("1.00,2.00", &[DiskChange::Remove("daily".to_owned())]));
    }

    // A file within the limits of its age is used: fetched 7 days before
    // now, or 5 minutes after it. A second more either way, a body that
    // the provider does not read, a stray file and a file named for
    // another kind are all removed.
    #[test]
    fn files_are_used_only_within_their_limits() {
        let folder = scratch("disk-limits");
        let disk = DiskCache::new(folder.clone(), "sample");
        let place = "1.00,2.00";
        let fits = |now: Time| {
            disk.apply(place, &[DiskChange::Write(sample("daily", "{}"))]);
            disk.load(place, now, &|_, _| true).len() == 1
        };
        assert!(fits(AT.plus(7 * 86400)));
        assert!(!fits(AT.plus(7 * 86400 + 1)));
        assert!(fits(AT.plus(-300)));
        assert!(!fits(AT.plus(-301)));

        disk.apply(place, &[DiskChange::Write(sample("daily", "{}"))]);
        assert!(disk.load(place, AT, &|_, _| false).is_empty());
        assert!(!folder.join("sample-daily.json").exists());

        disk.apply(place, &[DiskChange::Write(sample("daily", "{}"))]);
        fs::rename(
            folder.join("sample-daily.json"),
            folder.join("sample-hourly.json"),
        )
        .unwrap();
        fs::write(folder.join(".sample-daily.json.1.partial"), "{").unwrap();
        assert!(disk.load(place, AT, &|_, _| true).is_empty());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    }

    // A file whose freshness is missing, or written in another form than
    // the one the files are written in (with an offset, or with fractions
    // of a second), is not used and is removed, so that its lifetime is
    // never guessed.
    #[test]
    fn a_file_without_its_freshness_in_its_one_form_is_removed() {
        let folder = scratch("disk-fresh-until");
        let disk = DiskCache::new(folder.clone(), "sample");
        let place = "1.00,2.00";
        let file = folder.join("sample-daily.json");
        let written = AT.plus(3600).to_string();
        assert!(written.ends_with('Z'));
        let offset = written.replace('Z', "+00:00");
        let fractions = written.replace('Z', ".5Z");
        let forms = [None, Some(offset.as_str()), Some(fractions.as_str())];

        for form in forms {
            disk.apply(place, &[DiskChange::Write(sample("daily", "{}"))]);
            let mut value: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            assert_eq!(value["fresh_until"], written.as_str());
            let fields = value.as_object_mut().unwrap();
            match form {
                Some(text) => fields.insert("fresh_until".to_owned(), text.into()),
                None => fields.remove("fresh_until"),
            };
            fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
            assert!(disk.load(place, AT, &|_, _| true).is_empty(), "{form:?}");
            assert!(!file.exists(), "{form:?}");
        }
    }

    // The folder comes from the two variables alone: an absolute
    // XDG_CACHE_HOME gives its own folder; a relative one, or none, gives
    // the folder under HOME; a HOME that is unset, empty or relative counts
    // as no HOME, and with neither there is no folder, never one under the
    // working folder.
    #[test]
    fn the_cache_folder_comes_from_the_two_variables() {
        let app = crate::applet::APP_ID;
        let folder = |xdg: Option<&str>, home: Option<&str>| {
            cache_folder(xdg.map(OsStr::new), home.map(OsStr::new))
        };
        let in_xdg = Some(PathBuf::from(format!("/var/cache/u/{app}")));
        let in_home = Some(PathBuf::from(format!("/home/u/.cache/{app}")));
        assert_eq!(folder(Some("/var/cache/u"), Some("/home/u")), in_xdg);
        assert_eq!(folder(Some("/var/cache/u"), None), in_xdg);
        assert_eq!(folder(Some("cache"), Some("/home/u")), in_home);
        assert_eq!(folder(Some(""), Some("/home/u")), in_home);
        assert_eq!(folder(None, Some("/home/u")), in_home);
        assert_eq!(folder(None, None), None);
        assert_eq!(folder(Some("cache"), None), None);
        assert_eq!(folder(None, Some("")), None);
        assert_eq!(folder(None, Some("home/u")), None);
    }

    // A cache folder whose path runs through a plain file cannot be made,
    // by any user; the change fails, with no panic.
    #[test]
    fn a_folder_that_cannot_be_made_fails_the_change_only() {
        let base = scratch("disk-unwritable");
        fs::write(base.join("file"), "").unwrap();
        let disk = DiskCache::new(base.join("file/cache"), "sample");
        let made = disk.apply("1.00,2.00", &[DiskChange::Write(sample("daily", "{}"))]);
        assert!(!made);
        assert!(disk.load("1.00,2.00", AT, &|_, _| true).is_empty());
    }
}
