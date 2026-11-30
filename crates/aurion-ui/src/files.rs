//! The app's own small files: the TOML files of a folder, read capped because the user or
//! anything else may have put any bytes there, and a file replaced whole or not at all.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// The most entries of a folder looked at, TOML or not, so a folder of millions of files is
/// never walked whole.
const MAX_ENTRIES: usize = 4096;

/// Why a folder, or one file in it, was not read.
#[derive(Debug, thiserror::Error)]
pub(crate) enum FileError {
    /// The folder could not be listed, or an entry in it could not be read.
    #[error("the folder could not be listed: {0}")]
    Listing(std::io::Error),
    /// The folder holds more TOML files than are read.
    #[error("more than {0} files; the rest were skipped")]
    TooMany(usize),
    /// The entry is a folder, a device or another thing that is not a plain file.
    #[error("skipped, not a plain file")]
    NotAFile,
    /// The file could not be read.
    #[error("skipped, could not be read: {0}")]
    Io(#[from] std::io::Error),
}

/// Returns the paths of the TOML files in `dir`: the first `most` by name of those whose
/// extension is `toml` in any case, and why any entry was passed over; a missing folder gives
/// none and says nothing.
///
/// Which files are kept never depends on the order the file system lists them in.
pub(crate) fn toml_files(dir: &Path, most: usize) -> (Vec<PathBuf>, Vec<(PathBuf, FileError)>) {
    let mut refused = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Vec::new(), refused);
        }
        Err(error) => {
            return (
                Vec::new(),
                vec![(dir.to_path_buf(), FileError::Listing(error))],
            );
        }
    };
    let mut paths = Vec::new();
    for entry in entries.take(MAX_ENTRIES) {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(error) => {
                refused.push((dir.to_path_buf(), FileError::Listing(error)));
                continue;
            }
        };
        let toml = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("toml"));
        if toml {
            paths.push(path);
        }
    }
    if first_by_name(&mut paths, most) == Cut::Cut {
        refused.push((dir.to_path_buf(), FileError::TooMany(most)));
    }
    (paths, refused)
}

/// Whether a list was cut short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    /// Every path was kept.
    Whole,
    /// Some paths were dropped.
    Cut,
}

/// Sorts `paths` by name and keeps the first `most`, saying whether any were dropped.
fn first_by_name(paths: &mut Vec<PathBuf>, most: usize) -> Cut {
    paths.sort();
    if paths.len() > most {
        paths.truncate(most);
        Cut::Cut
    } else {
        Cut::Whole
    }
}

/// Returns the bytes of the plain file at `path`, reading at most one byte past `most`, so a
/// huge file is never read whole and the caller can tell it is too large.
///
/// # Errors
///
/// [`FileError::NotAFile`] when `path` is not a plain file, so a pipe or a device is never
/// opened, and [`FileError::Io`] when it cannot be read.
pub(crate) fn read_capped(path: &Path, most: usize) -> Result<Vec<u8>, FileError> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(FileError::NotAFile);
    }
    let file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(FileError::NotAFile);
    }
    let mut bytes = Vec::new();
    let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    file.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Numbers the files written beside their targets, so two writes never share one.
static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

/// The writes of one file: the number of the newest, and how many are running.
#[derive(Debug, Default)]
struct Ledger {
    /// The number of the newest write issued.
    latest: AtomicU64,
    /// How many writes are between their start and their end; the lock is held only to
    /// change or read it, never across a write.
    running: Mutex<u32>,
    /// Woken when a write ends.
    ended: Condvar,
}

/// Hands out [`Ticket`]s for the writes of one file, each newer than the last, so a write
/// that finishes after a newer one never lands over it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tickets(Arc<Ledger>);

/// Whether the writes running when [`Tickets::settle`] was called ended in time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    /// None is running.
    Quiet,
    /// One still ran when the time given was up.
    TimedOut,
}

impl Tickets {
    /// Returns the ticket of a new write, which makes every earlier one stale.
    pub(crate) fn issue(&self) -> Ticket {
        let mine = self.0.latest.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        Ticket {
            mine,
            ledger: Arc::clone(&self.0),
        }
    }

    /// Waits at most `most` for the writes running now to end.
    ///
    /// Call it after issuing the ticket of the write to make: a write that starts later sees
    /// that ticket and never lands, and one already past its check is waited for, so the
    /// write made after this is the last to land.
    pub(crate) fn settle(&self, most: Duration) -> Settled {
        let Ok(running) = self.0.running.lock() else {
            return Settled::TimedOut;
        };
        match self
            .0
            .ended
            .wait_timeout_while(running, most, |running| *running > 0)
        {
            Ok((_, waited)) if !waited.timed_out() => Settled::Quiet,
            Ok(_) | Err(_) => Settled::TimedOut,
        }
    }
}

/// One write's place among the writes of its file.
#[derive(Clone, Debug)]
pub(crate) struct Ticket {
    /// Its number.
    mine: u64,
    /// The writes of its file.
    ledger: Arc<Ledger>,
}

impl Ticket {
    /// Returns whether no newer write has been issued.
    fn newest(&self) -> bool {
        self.ledger.latest.load(Ordering::SeqCst) == self.mine
    }

    /// Counts this write as running until the returned guard drops.
    fn start(&self) -> Running<'_> {
        if let Ok(mut running) = self.ledger.running.lock() {
            *running = running.saturating_add(1);
        }
        Running(&self.ledger)
    }
}

/// A write counted as running; dropping it ends the write and wakes [`Tickets::settle`].
struct Running<'a>(&'a Ledger);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        if let Ok(mut running) = self.0.running.lock() {
            *running = running.saturating_sub(1);
        }
        self.0.ended.notify_all();
    }
}

/// What became of a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Written {
    /// The file holds the bytes.
    Done,
    /// A newer write was issued first, so these bytes were dropped and the file left alone.
    Superseded,
}

/// Replaces the file at `path` with `bytes` whole or not at all: they are written to a file
/// of their own beside it and flushed, which is then renamed over it. The folder is made
/// when missing.
///
/// # Errors
///
/// The I/O error of the step that failed; the old file is then left as it was.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_newest(path, bytes, &Tickets::default().issue()).map(|_| ())
}

/// Replaces the file at `path` with `bytes` as [`write_atomic`] does, unless a write newer
/// than `ticket` was issued before the rename: then the bytes are dropped.
///
/// The file beside the target is made new, never opened over one already there, and is
/// removed whenever the write does not land, so a failed write leaves nothing behind.
///
/// # Errors
///
/// The I/O error of the step that failed; the old file is then left as it was.
pub(crate) fn write_newest(path: &Path, bytes: &[u8], ticket: &Ticket) -> std::io::Result<Written> {
    let _running = ticket.start();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed)
    ));
    let temporary = PathBuf::from(temporary);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    match land(file, (&temporary, path), bytes, ticket) {
        Ok(Written::Done) => Ok(Written::Done),
        Ok(Written::Superseded) => std::fs::remove_file(&temporary).map(|()| Written::Superseded),
        Err(error) => {
            if let Err(left) = std::fs::remove_file(&temporary) {
                crate::report(&format!("{} was left behind: {left}", temporary.display()));
            }
            Err(error)
        }
    }
}

/// Writes `bytes` to `file`, made new at `temporary`, flushes it and renames it over `path`
/// while `ticket` is the newest write; the caller removes `temporary` when it does not land.
///
/// # Errors
///
/// The I/O error of the write, the flush or the rename.
fn land(
    mut file: std::fs::File,
    (temporary, path): (&Path, &Path),
    bytes: &[u8],
    ticket: &Ticket,
) -> std::io::Result<Written> {
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    if !ticket.newest() {
        return Ok(Written::Superseded);
    }
    std::fs::rename(temporary, path)?;
    Ok(Written::Done)
}

/// Returns the value of `T` whose word, as its `&'static str` gives it, is `word`.
pub(crate) fn from_word<T>(word: &str) -> Option<T>
where
    T: strum::VariantArray + Copy + Into<&'static str>,
{
    T::VARIANTS
        .iter()
        .copied()
        .find(|value| Into::<&'static str>::into(*value) == word)
}

/// Returns the word a saved file writes for `value`.
pub(crate) fn word<T: Into<&'static str>>(value: T) -> &'static str {
    value.into()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Returns a new empty folder under the system's temporary folder for test `test`.
    ///
    /// # Panics
    ///
    /// When the folder cannot be made.
    pub(crate) fn scratch(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurion-{test}-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Checks that writes never share a file beside their target, so a folder left at the
    /// old shared name does not stop a write, and that a stale write leaves the newer file
    /// and nothing else behind.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_stale_write_never_lands_over_a_newer_one() {
        let dir = scratch("write-newest");
        let path = dir.join("prefs.toml");
        std::fs::create_dir(dir.join("prefs.toml.tmp")).unwrap();
        let tickets = Tickets::default();
        let older = tickets.issue();
        let newer = tickets.issue();
        assert_eq!(write_newest(&path, b"new", &newer).unwrap(), Written::Done);
        assert_eq!(
            write_newest(&path, b"old", &older).unwrap(),
            Written::Superseded
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["prefs.toml", "prefs.toml.tmp"]);
    }

    /// Checks a write that fails after its file beside the target was made, here a rename over
    /// a folder: it errors and leaves the folder alone and nothing else.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let dir = scratch("write-fails");
        let path = dir.join("prefs.toml");
        std::fs::create_dir(&path).unwrap();
        assert!(write_atomic(&path, b"lost = 1\n").is_err());
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(left.len(), 1);
        assert!(path.is_dir());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Checks waiting for the writes of a file: one running keeps it from settling within no
    /// time; once it ends, it settles at once.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_running_write_is_waited_for() {
        let tickets = Tickets::default();
        let older = tickets.issue();
        let running = older.start();
        let _closing = tickets.issue();
        assert_eq!(tickets.settle(Duration::ZERO), Settled::TimedOut);
        drop(running);
        assert_eq!(tickets.settle(Duration::ZERO), Settled::Quiet);
        assert!(!older.newest());
    }

    /// Checks the cap on files: whatever order they are listed in, the first by name are kept,
    /// and a cut is said.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_cap_keeps_the_first_by_name() {
        let mut listed: Vec<PathBuf> = ["c.toml", "a.toml", "d.toml", "b.toml"]
            .map(PathBuf::from)
            .to_vec();
        assert_eq!(first_by_name(&mut listed, 2), Cut::Cut);
        assert_eq!(listed, [PathBuf::from("a.toml"), PathBuf::from("b.toml")]);
        let mut few = vec![PathBuf::from("z.toml"), PathBuf::from("y.toml")];
        assert_eq!(first_by_name(&mut few, 2), Cut::Whole);
        assert_eq!(few, [PathBuf::from("y.toml"), PathBuf::from("z.toml")]);
    }

    /// Checks a capped read: a file at the cap is read whole, one past it gives one byte more
    /// and no further, and a folder is refused as not a file.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reads_stop_one_past_the_cap() {
        let dir = scratch("files-cap");
        let path = dir.join("big.toml");
        std::fs::write(&path, vec![b'a'; 100]).unwrap();
        assert_eq!(read_capped(&path, 100).unwrap().len(), 100);
        assert_eq!(read_capped(&path, 10).unwrap().len(), 11);
        assert!(matches!(read_capped(&dir, 10), Err(FileError::NotAFile)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Checks an atomic write: it makes the folder, replaces an old file whole, and leaves no
    /// temporary file behind.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn writes_replace_the_file_whole() {
        let dir = scratch("files-write");
        let path = dir.join("nested").join("prefs.toml");
        write_atomic(&path, b"first = 1\n").unwrap();
        write_atomic(&path, b"second = 2\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second = 2\n");
        let left: Vec<_> = std::fs::read_dir(dir.join("nested")).unwrap().collect();
        assert_eq!(left.len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
