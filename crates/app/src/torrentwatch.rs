//! Torrent settings → a watched folder for .torrent files (#2738): each .torrent saved there is
//! added once, with Add torrent or straight away as chosen.
//!
//! A thread of its own does everything that touches the folder, so a drive or a server that
//! answers slowly never holds a window. It sleeps until the system says the folder changed
//! (`folder_events` in win32.rs and unix.rs), and looks by itself only now and then: seldom
//! where those notifications tell everything, every [`FALLBACK`] where they don't (a network
//! folder, a removable drive, a folder that isn't there).
//!
//! A file is taken once it is whole: its size and date the same for [`SETTLE`], and its contents
//! a torrent. Which files were handled is kept in MDM's own torrent data (`watched.json`), so a
//! file is offered once, and again only when it changes or comes back after it was gone. It is
//! written when a file has been dealt with, not when it is found: files still waiting for their
//! turn when MDM quits are offered at the next start.
//!
//! What becomes of the .torrent afterwards is the person's choice ([`After`]): it stays (the
//! default), is renamed, or goes to the bin. Never deleted for good, and only the very file that
//! was added: one changed since is left alone.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[cfg(unix)]
use crate::unix::folder_events::{FolderEvents, FolderWake};
#[cfg(windows)]
use crate::win32::folder_events::{FolderEvents, FolderWake};

/// How long a file must stay the same before it is read (one being copied keeps growing).
const SETTLE: Duration = Duration::from_secs(1);

/// The least time between two looks because of a change: a folder many files are being written
/// to (downloads saved there) isn't listed for each of them.
const GAP: Duration = Duration::from_secs(2);

/// How often the folder is looked at where the system's notifications don't tell everything.
const FALLBACK: Duration = Duration::from_secs(15);

/// How often where they do: only in case one was missed. macOS tells files that come and go,
/// not one written again in place.
const SELDOM: Duration = Duration::from_secs(if cfg!(target_os = "macos") { 60 } else { 600 });

/// How long a file that can't be read, or isn't a torrent, is given to become one: a copy that
/// stalls, a program that still holds it.
const GRACE: Duration = Duration::from_secs(30);

/// The file in MDM's torrent data where the files handled are kept.
const FILE: &str = "watched.json";

/// A file as it was when it was handled: its size and when it last changed (seconds).
type Seen = (u64, i64);

/// Torrent settings → Watched folder: what becomes of a .torrent once its torrent is added.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum After {
    Rename,
    /// The Recycle Bin or the Trash; a file no bin takes stays.
    Bin,
    /// Also what a newer MDM's choice reads as here: nothing is done to the file.
    #[default]
    #[serde(other)]
    Keep,
}

/// The choices, in the list's order. Android has no bin.
pub const AFTER: &[(After, &str)] = &[
    // i18n: Torrent settings → Watched folder, "Once added, the .torrent file": it isn't touched
    (After::Keep, crate::i18n::mark("Stays where it is")),
    (
        After::Rename,
        // i18n: Torrent settings → Watched folder, "Once added, the .torrent file": ".torrent.added" is the new ending, not translated
        crate::i18n::mark("Is renamed to end in .torrent.added"),
    ),
    #[cfg(windows)]
    (
        After::Bin,
        // i18n: Torrent settings → Watched folder, "Once added, the .torrent file" (Windows)
        crate::i18n::mark("Goes to the Recycle Bin"),
    ),
    #[cfg(all(unix, not(target_os = "android")))]
    (
        After::Bin,
        // i18n: Torrent settings → Watched folder, "Once added, the .torrent file" (macOS, Linux)
        crate::i18n::mark("Goes to the Trash"),
    ),
];

/// A .torrent of the watched folder whose turn it is.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    /// Its name as shown.
    pub name: String,
    seen: Seen,
    /// Its torrent's info hash, or why it can't be added.
    pub what: Result<String, String>,
    /// Others came with it: no progress window for each.
    pub many: bool,
}

#[cfg(test)]
impl Found {
    /// One of this name, for the tests that add it.
    pub fn named(name: &str) -> Found {
        Found {
            path: name.into(),
            name: name.into(),
            seen: (0, 0),
            what: Ok(String::new()),
            many: false,
        }
    }
}

/// The watched folder as the app has it: the thread that looks in it, and what it found.
#[derive(Default)]
pub struct Watch {
    dir: PathBuf,
    worker: Option<Worker>,
}

struct Worker {
    shared: Arc<Shared>,
    wake: FolderWake,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    found: VecDeque<Found>,
    /// Files dealt with, for the thread to record: with what to do to the .torrent.
    done: Vec<(Found, After)>,
    /// Files that couldn't be renamed or binned: the name, and why.
    stayed: Vec<(String, String)>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Not waited for: it may be held by a server that doesn't answer.
        self.shared.stop.store(true, Ordering::Release);
        self.wake.wake();
    }
}

/// The watched folder that isn't there now, for Torrent settings to say so.
static GONE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Whether `dir` is the watched folder and wasn't there at the last look.
pub fn gone(dir: &str) -> bool {
    let gone = GONE.lock().unwrap_or_else(PoisonError::into_inner);
    gone.as_deref()
        .is_some_and(|g| g == Path::new(dir.trim()) && !dir.trim().is_empty())
}

fn set_gone(dir: Option<&Path>) {
    *GONE.lock().unwrap_or_else(PoisonError::into_inner) = dir.map(Path::to_owned);
}

impl Watch {
    /// Watches `dir` from now on (nothing changes when it is the one watched), keeping what was
    /// handled in `state` (MDM's torrent data). `wake` is called from the thread when there is
    /// something to take.
    pub fn follow(&mut self, dir: &Path, state: Option<PathBuf>, wake: impl Fn() + Send + 'static) {
        if self.dir == dir {
            return;
        }
        self.worker = None;
        // Also when the thread can't start: not tried again at each frame.
        self.dir = dir.to_owned();
        set_gone(None);
        let shared = Arc::<Shared>::default();
        let (mut look, theirs) = (Look::new(dir, state), shared.clone());
        let started = FolderEvents::new().and_then(|(mut events, waker)| {
            std::thread::Builder::new()
                .name("torrent-watch".into())
                .spawn(move || run(&mut look, &mut events, &theirs, &wake))?;
            Ok(waker)
        });
        match started {
            Ok(wake) => self.worker = Some(Worker { shared, wake }),
            Err(e) => tracing::warn!("watched folder: it can't be watched: {e}"),
        }
    }

    /// No folder is watched any more; what waited is forgotten (still there, not recorded).
    pub fn stop(&mut self) {
        if !self.dir.as_os_str().is_empty() {
            *self = Watch::default();
            set_gone(None);
        }
    }

    /// The next file whose turn it is.
    pub fn take(&self) -> Option<Found> {
        self.worker.as_ref()?.shared.lock().found.pop_front()
    }

    /// Files whose renaming or binning failed: the name, and why.
    pub fn stayed(&self) -> Vec<(String, String)> {
        self.worker
            .as_ref()
            .map(|w| std::mem::take(&mut w.shared.lock().stayed))
            .unwrap_or_default()
    }

    /// `found` was dealt with: never offered again as it is, and `after` done to the file.
    pub fn done(&self, found: Found, after: After) {
        if let Some(w) = &self.worker {
            w.shared.lock().done.push((found, after));
            w.wake.wake();
        }
    }
}

/// The thread: what the app dealt with recorded, a look when the folder changed or it is time,
/// then asleep.
fn run(look: &mut Look, events: &mut FolderEvents, shared: &Shared, wake: &dyn Fn()) {
    look.load();
    let mut changed = false;
    let mut next = Instant::now();
    let mut earliest = next;
    loop {
        let done = std::mem::take(&mut shared.lock().done);
        let stayed = look.finish(done);
        if shared.stopped() {
            return;
        }
        if !stayed.is_empty() {
            shared.lock().stayed.extend(stayed);
            wake();
        }
        let now = Instant::now();
        if now >= next || (changed && now >= earliest) {
            changed = false;
            // Before the look: what changes during it is told.
            let told = events.arm(&look.dir);
            let was = look.gone;
            let (found, again) = look.look(now, &|| shared.stopped());
            if shared.stopped() {
                return;
            }
            if look.gone != was {
                tracing::info!(
                    "watched folder: {}",
                    if look.gone {
                        "it isn't there"
                    } else {
                        "it is back"
                    }
                );
            }
            set_gone(look.gone.then_some(look.dir.as_path()));
            if !found.is_empty() {
                shared.lock().found.extend(found);
                wake();
            }
            let now = Instant::now();
            earliest = now + GAP;
            next = now + again.unwrap_or(if told && !look.gone { SELDOM } else { FALLBACK });
        }
        let until = if changed { earliest.min(next) } else { next };
        let limit = until.saturating_duration_since(Instant::now());
        // A change known already: only the app is waited for until the next look.
        changed |= events.wait(limit, !changed);
    }
}

/// A file not taken yet: as it is, and since when.
struct Waiting {
    seen: Seen,
    since: Instant,
}

/// What is known of the folder's files.
struct Look {
    dir: PathBuf,
    state: Option<PathBuf>,
    /// The files dealt with, as they were (`watched.json`).
    seen: HashMap<String, Seen>,
    /// The files handed to the app since this start, as they were.
    offered: HashMap<String, Seen>,
    waiting: HashMap<String, Waiting>,
    /// The disk the folder was on when something was in it ([`volume`]).
    disk: Option<u64>,
    gone: bool,
}

impl Look {
    fn new(dir: &Path, state: Option<PathBuf>) -> Look {
        Look {
            dir: dir.to_owned(),
            state: state.map(|s| s.join(FILE)),
            seen: HashMap::new(),
            offered: HashMap::new(),
            waiting: HashMap::new(),
            // Windows says itself that a drive isn't there.
            disk: cfg!(windows).then_some(0),
            gone: false,
        }
    }

    /// What was handled in this folder before (another folder's record isn't this one's).
    fn load(&mut self) {
        if let Some((dir, seen)) = self.state.as_deref().and_then(load)
            && dir == self.dir
        {
            self.seen = seen;
        }
    }

    /// One look at `now`: the files whose turn it is, and when to look again if a file is being
    /// waited for. `stop` ends a long one.
    fn look(&mut self, now: Instant, stop: &dyn Fn() -> bool) -> (Vec<Found>, Option<Duration>) {
        let Some((listing, disk)) = list(&self.dir) else {
            // Gone for now (a drive taken out, a server that is off): what was handled there
            // is remembered for when it is back.
            self.gone = true;
            return (Vec::new(), None);
        };
        self.gone = false;
        // An empty folder may be one whose disk isn't mounted: on another disk than its files
        // were, or not known yet.
        if !listing.is_empty() || self.disk == Some(disk) {
            let there = |name: &String| listing.contains_key(name);
            let before = self.seen.len();
            self.seen.retain(|name, _| there(name));
            self.offered.retain(|name, _| there(name));
            self.waiting.retain(|name, _| there(name));
            self.disk = Some(disk);
            if self.seen.len() != before {
                self.save();
            }
        }
        let mut found = Vec::new();
        let mut told = false;
        for (name, (path, seen)) in &listing {
            if stop() {
                break;
            }
            if self.seen.get(name) == Some(seen) || self.offered.get(name) == Some(seen) {
                self.waiting.remove(name);
                continue;
            }
            let same = self.waiting.get(name).filter(|w| w.seen == *seen);
            let Some(since) = same.map(|w| w.since) else {
                let (seen, since) = (*seen, now);
                self.waiting.insert(name.clone(), Waiting { seen, since });
                continue;
            };
            let still = now.saturating_duration_since(since);
            // An empty file is one being written: a change will tell.
            if seen.0 == 0 || still < SETTLE {
                continue;
            }
            let (what, bad) = match read(path) {
                Ok(hash) => (Ok(hash), false),
                Err(Unread::Gone) => {
                    self.waiting.remove(name);
                    continue;
                }
                Err(_) if still < GRACE => continue,
                Err(Unread::Unreadable(why)) => (Err(why), false),
                Err(Unread::NotATorrent(why)) => (Err(why), true),
            };
            self.waiting.remove(name);
            self.offered.insert(name.clone(), *seen);
            // Its contents won't do until they change. One that couldn't be read is tried again
            // at the next start.
            if bad {
                self.seen.insert(name.clone(), *seen);
                told = true;
            }
            found.push(Found {
                path: path.clone(),
                name: name.clone(),
                seen: *seen,
                what,
                many: false,
            });
        }
        if told {
            self.save();
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        let many = found.len() > 1;
        for f in &mut found {
            f.many = many;
        }
        // Soon for one just written, less often for one that stays unreadable, an empty one not
        // for ever.
        let again = self
            .waiting
            .values()
            .map(|w| (w, now.saturating_duration_since(w.since)))
            .filter(|(w, still)| w.seen.0 > 0 || *still < GRACE)
            .map(|(_, still)| still.max(SETTLE))
            .min()
            .map(|d| d.min(GRACE / 4));
        (found, again)
    }

    /// Records the files the app dealt with and does what was chosen to each: those it couldn't
    /// be done to, and why.
    fn finish(&mut self, done: Vec<(Found, After)>) -> Vec<(String, String)> {
        let mut stayed = Vec::new();
        let mut record = false;
        for (found, after) in done {
            // From the folder watched before.
            if found.path.parent() != Some(self.dir.as_path()) {
                continue;
            }
            self.seen.insert(found.name.clone(), found.seen);
            record = true;
            // Only the file that was added: not one saved over it since.
            if after == After::Keep || stat(&found.path) != Some(found.seen) {
                continue;
            }
            let res = match after {
                After::Rename => rename(&found.path),
                _ => crate::trash::to_bin(&found.path),
            };
            match res {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    tracing::warn!("watched folder: a .torrent stayed: {e}");
                    stayed.push((found.name, e.to_string()));
                }
            }
        }
        if record {
            self.save();
        }
        stayed
    }

    fn save(&self) {
        let Some(file) = &self.state else { return };
        let v = serde_json::json!({ "dir": self.dir.to_string_lossy(), "seen": self.seen });
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = craft_atomic::atomic_write(file, v.to_string().as_bytes()) {
            tracing::warn!("watched folder: its record could not be saved: {e}");
        }
    }
}

/// A folder's .torrent files by name: where each is, and as it is.
type Listing = HashMap<String, (PathBuf, Seen)>;

/// The folder's .torrent files, and its disk ([`volume`]); None when it can't be listed whole (a part
/// of a list isn't taken for all of it: the files missing would count as gone).
fn list(dir: &Path) -> Option<(Listing, u64)> {
    let disk = volume(&std::fs::metadata(dir).ok()?);
    let mut files = Listing::new();
    for entry in std::fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_torrent(&name) {
            continue;
        }
        let path = entry.path();
        // Links and folders aren't followed.
        if let Some(seen) = stat(&path) {
            files.insert(name, (path, seen));
        }
    }
    Some((files, disk))
}

/// A plain file's size and when it last changed.
fn stat(path: &Path) -> Option<Seen> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let changed = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    meta.is_file().then_some((meta.len(), changed))
}

/// Which disk a folder is on: a place where another is mounted, or none any more, has another
/// number. Windows says a missing drive itself.
#[cfg(unix)]
fn volume(meta: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::dev(meta)
}

#[cfg(windows)]
fn volume(_meta: &std::fs::Metadata) -> u64 {
    0
}

/// Why a file wasn't taken.
enum Unread {
    Gone,
    Unreadable(String),
    NotATorrent(String),
}

/// The info hash of the torrent in `path`, read whole.
fn read(path: &Path) -> Result<String, Unread> {
    let bytes = mdm_torrent::read_file(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Unread::Gone,
        std::io::ErrorKind::InvalidData => Unread::NotATorrent(
            crate::i18n::t("this is not a magnet link or a .torrent file").to_owned(),
        ),
        _ => Unread::Unreadable(e.to_string()),
    })?;
    mdm_torrent::info_hash_of(&bytes).map_err(|e| Unread::NotATorrent(crate::errors::torrent(&e)))
}

/// `x.torrent` → `x.torrent.added` (`x (2).torrent.added` when that is taken); no file is ever
/// replaced.
fn rename(path: &Path) -> std::io::Result<()> {
    let (Some(stem), Some(ext)) = (path.file_stem(), path.extension()) else {
        return Err(std::io::ErrorKind::InvalidInput.into());
    };
    let mut last = std::io::Error::from(std::io::ErrorKind::AlreadyExists);
    for n in 1..100 {
        let mut name = OsString::from(stem);
        if n > 1 {
            name.push(format!(" ({n})"));
        }
        name.push(".");
        name.push(ext);
        name.push(".added");
        let to = path.with_file_name(name);
        #[cfg(windows)]
        let res = crate::win32::rename_no_replace(path, &to);
        #[cfg(unix)]
        let res = crate::unix::rename_no_replace(path, &to);
        match res {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = e,
            other => return other,
        }
    }
    Err(last)
}

/// A `.torrent` file's name (any letter case).
fn is_torrent(name: &str) -> bool {
    name.len() > ".torrent".len() && name.to_ascii_lowercase().ends_with(".torrent")
}

fn load(file: &Path) -> Option<(PathBuf, HashMap<String, Seen>)> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let dir = PathBuf::from(v.get("dir")?.as_str()?);
    let seen = serde_json::from_value(v.get("seen")?.clone()).ok()?;
    Some((dir, seen))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole .torrent of one file named `name`.
    fn torrent(name: &str) -> Vec<u8> {
        let head = format!(
            "d4:infod6:lengthi9e4:name{}:{name}12:piece lengthi16384e6:pieces20:",
            name.len()
        );
        [head.as_bytes(), &[7; 20], b"ee"].concat()
    }

    struct Folder {
        _tmp: tempfile::TempDir,
        dir: PathBuf,
        state: PathBuf,
        now: Instant,
    }

    impl Folder {
        fn new() -> Folder {
            let tmp = tempfile::tempdir().unwrap();
            let (dir, state) = (tmp.path().join("watch"), tmp.path().join("state"));
            std::fs::create_dir_all(&dir).unwrap();
            Folder {
                _tmp: tmp,
                dir,
                state,
                now: Instant::now(),
            }
        }

        fn put(&self, name: &str, bytes: &[u8]) {
            std::fs::write(self.dir.join(name), bytes).unwrap();
        }

        /// MDM started: what was handled before is read.
        fn started(&self) -> Look {
            let mut look = Look::new(&self.dir, Some(self.state.clone()));
            look.load();
            look
        }

        /// A look `after` the last one.
        fn look(&mut self, look: &mut Look, after: Duration) -> Vec<Found> {
            self.now += after;
            look.look(self.now, &|| false).0
        }

        /// Two looks, a settled file apart: what is there and whole.
        fn settled(&mut self, look: &mut Look) -> Vec<Found> {
            let mut found = self.look(look, SETTLE);
            found.extend(self.look(look, SETTLE));
            found
        }
    }

    fn names(found: &[Found]) -> Vec<&str> {
        found.iter().map(|f| f.name.as_str()).collect()
    }

    fn deal(look: &mut Look, found: Vec<Found>, after: After) -> Vec<(String, String)> {
        look.finish(found.into_iter().map(|f| (f, after)).collect())
    }

    /// Each .torrent is offered once, across a restart too; again when it changes, or when it
    /// comes back after it was gone. Other files, folders and empty files never.
    #[test]
    fn each_torrent_saved_in_the_folder_is_offered_once() {
        let mut f = Folder::new();
        f.put("a.torrent", &torrent("a"));
        f.put("B.TORRENT", &torrent("b"));
        f.put("notes.txt", b"x");
        f.put("empty.torrent", b"");
        std::fs::create_dir_all(f.dir.join("folder.torrent")).unwrap();
        let mut look = f.started();
        let found = f.settled(&mut look);
        assert_eq!(names(&found), ["B.TORRENT", "a.torrent"]);
        assert!(found.iter().all(|f| f.many && f.what.is_ok()));
        // Handed over, not dealt with yet: not offered twice.
        assert!(f.settled(&mut look).is_empty());
        assert!(deal(&mut look, found, After::Keep).is_empty());
        let mut look = f.started();
        assert!(f.settled(&mut look).is_empty(), "a restart");
        assert!(f.dir.join("a.torrent").exists(), "kept by default");
        // Another torrent saved under the name.
        f.put("a.torrent", &torrent("another"));
        let found = f.settled(&mut look);
        assert_eq!(names(&found), ["a.torrent"]);
        assert!(!found[0].many);
        deal(&mut look, found, After::Keep);
        // Gone, then back.
        std::fs::remove_file(f.dir.join("B.TORRENT")).unwrap();
        assert!(f.settled(&mut look).is_empty());
        f.put("B.TORRENT", &torrent("b"));
        assert_eq!(names(&f.settled(&mut look)), ["B.TORRENT"]);
    }

    /// MDM quits with files waiting for their turn: only those dealt with are recorded.
    #[test]
    fn files_not_dealt_with_are_offered_after_a_restart() {
        let mut f = Folder::new();
        for n in 0..40 {
            f.put(&format!("{n:02}.torrent"), &torrent(&n.to_string()));
        }
        let mut look = f.started();
        let mut found = f.settled(&mut look);
        assert_eq!(found.len(), 40);
        let rest = found.split_off(3);
        deal(&mut look, found, After::Keep);
        let mut look = f.started();
        let again = f.settled(&mut look);
        assert_eq!(names(&again), names(&rest));
    }

    /// What 0.6.1 recorded still counts: its files aren't offered again.
    #[test]
    fn the_record_of_an_older_mdm_is_kept() {
        let mut f = Folder::new();
        f.put("old.torrent", &torrent("old"));
        f.put("new.torrent", &torrent("new"));
        let (size, changed) = stat(&f.dir.join("old.torrent")).unwrap();
        std::fs::create_dir_all(&f.state).unwrap();
        let v = serde_json::json!({
            "dir": f.dir.to_string_lossy(), "seen": { "old.torrent": [size, changed] }
        });
        std::fs::write(f.state.join(FILE), v.to_string()).unwrap();
        let mut look = f.started();
        assert_eq!(names(&f.settled(&mut look)), ["new.torrent"]);
    }

    /// A file being copied: not taken while it grows, nor while half of it is there; taken once
    /// it is whole. One that stays broken is said once, not at each start.
    #[test]
    fn a_half_copied_file_waits_until_it_is_whole() {
        let mut f = Folder::new();
        let whole = torrent("copied");
        f.put("copy.torrent", &whole[..20]);
        let mut look = f.started();
        assert!(f.settled(&mut look).is_empty());
        f.put("copy.torrent", &whole[..50]);
        assert!(f.settled(&mut look).is_empty());
        f.put("copy.torrent", &whole);
        assert!(f.look(&mut look, SETTLE).is_empty(), "just changed");
        let found = f.look(&mut look, SETTLE);
        assert_eq!(names(&found), ["copy.torrent"]);
        assert_eq!(
            found[0].what.as_ref().ok(),
            mdm_torrent::info_hash_of(&whole).ok().as_ref()
        );
        deal(&mut look, found, After::Keep);

        f.put("broken.torrent", &whole[..50]);
        assert!(f.settled(&mut look).is_empty());
        let found = f.look(&mut look, GRACE);
        assert_eq!(names(&found), ["broken.torrent"]);
        assert!(found[0].what.is_err());
        assert!(f.look(&mut look, GRACE).is_empty());
        let mut look = f.started();
        assert!(f.settled(&mut look).is_empty());
        assert!(f.look(&mut look, GRACE).is_empty());
    }

    /// A folder that isn't there any more (a drive taken out) keeps its record: back, nothing
    /// is offered again. So does one that is there but empty at the start, its disk perhaps not
    /// mounted yet.
    #[test]
    fn a_folder_that_vanishes_is_remembered() {
        let mut f = Folder::new();
        f.put("a.torrent", &torrent("a"));
        let mut look = f.started();
        let found = f.settled(&mut look);
        deal(&mut look, found, After::Keep);
        let away = f.dir.with_file_name("away");
        std::fs::rename(&f.dir, &away).unwrap();
        assert!(f.settled(&mut look).is_empty());
        assert!(look.gone);
        std::fs::rename(&away, &f.dir).unwrap();
        assert!(f.settled(&mut look).is_empty());
        assert!(!look.gone);
        if cfg!(unix) {
            std::fs::rename(&f.dir, &away).unwrap();
            std::fs::create_dir(&f.dir).unwrap();
            let mut look = f.started();
            assert!(f.settled(&mut look).is_empty());
            std::fs::remove_dir(&f.dir).unwrap();
            std::fs::rename(&away, &f.dir).unwrap();
            assert!(f.settled(&mut look).is_empty(), "mounted late");
        }
    }

    /// Another folder starts afresh, whatever the record says.
    #[test]
    fn another_folder_starts_afresh() {
        let mut f = Folder::new();
        f.put("a.torrent", &torrent("a"));
        let mut look = f.started();
        let found = f.settled(&mut look);
        deal(&mut look, found, After::Keep);
        f.dir = f.dir.with_file_name("other");
        std::fs::create_dir(&f.dir).unwrap();
        f.put("a.torrent", &torrent("a"));
        let mut look = f.started();
        assert_eq!(names(&f.settled(&mut look)), ["a.torrent"]);
    }

    /// The .torrent afterwards: renamed, never over another file, or sent to the bin (a test's
    /// removes it); one that changed since it was added is left alone.
    #[test]
    fn the_file_is_renamed_or_binned_only_as_it_was_added() {
        let mut f = Folder::new();
        f.put("a.torrent", &torrent("a"));
        f.put("a.torrent.added", b"an earlier one");
        f.put("b.torrent", &torrent("b"));
        f.put("c.torrent", &torrent("c"));
        f.put("d.torrent", &torrent("d"));
        let mut look = f.started();
        let mut found = f.settled(&mut look);
        assert_eq!(found.len(), 4);
        let changed = found.pop().unwrap();
        let bin = found.pop().unwrap();
        assert!(deal(&mut look, found, After::Rename).is_empty());
        let earlier = std::fs::read(f.dir.join("a.torrent.added")).unwrap();
        assert_eq!(earlier, b"an earlier one");
        assert!(f.dir.join("a (2).torrent.added").exists());
        assert!(f.dir.join("b.torrent.added").exists());
        assert!(!f.dir.join("a.torrent").exists() && !f.dir.join("b.torrent").exists());
        assert!(deal(&mut look, vec![bin], After::Bin).is_empty());
        assert!(!f.dir.join("c.torrent").exists());
        f.put("d.torrent", &torrent("saved over it"));
        assert!(deal(&mut look, vec![changed], After::Bin).is_empty());
        assert!(f.dir.join("d.torrent").exists());
        // The new one is offered, the renamed ones aren't.
        assert_eq!(names(&f.settled(&mut look)), ["d.torrent"]);
    }

    /// A newer MDM's choice reads as the one that leaves the file alone.
    #[test]
    fn an_unknown_choice_keeps_the_file() {
        let read = |s: &str| serde_json::from_str::<After>(s).unwrap();
        assert_eq!(read("\"shred\""), After::Keep);
        for (a, _) in AFTER {
            assert_eq!(read(&serde_json::to_string(a).unwrap()), *a);
        }
    }

    /// The thread, with the system's own notifications: a file saved after the first look is
    /// found long before the next look MDM makes by itself ([`SELDOM`]).
    #[test]
    fn the_system_tells_of_a_new_file() {
        let f = Folder::new();
        f.put("first.torrent", &torrent("first"));
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watch = Watch::default();
        watch.follow(&f.dir, Some(f.state.clone()), move || {
            let _ = tx.send(());
        });
        let wait = Duration::from_secs(40);
        assert!(wait < SELDOM);
        rx.recv_timeout(wait).expect("the file already there");
        let first = watch.take().unwrap();
        assert_eq!(first.name, "first.torrent");
        f.put("second.torrent", &torrent("second"));
        rx.recv_timeout(wait).expect("the file saved later");
        let second = watch.take().unwrap();
        assert_eq!(second.name, "second.torrent");
        assert!(watch.take().is_none());
        watch.stop();
        assert!(watch.take().is_none());
    }
}
