//! The excluded file names (Add torrent → Excluded names..., #2696, #2738) where nobody ticks a
//! torrent's files: a torrent added without asking (an RSS rule, the watched folder, Link
//! grabber's magnet links, a paired device, an aria2 program) and a magnet link that goes
//! straight to a debrid account. Add torrent unticks the files itself (torrentdlg.rs); what a
//! line of the list means is filematch.rs's.
//!
//! Also which files a list names, for the windows that show a torrent's files: [`Kept`].

use std::sync::Arc;

use crate::filematch::Excluded;

/// What a torrent added without asking downloads.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    /// Every file: the list names none of them.
    All,
    /// The files the list leaves (their indexes in the torrent, in order), and how many it names.
    Some(Vec<usize>, usize),
    /// The list names every file: nothing to download, so the torrent isn't added.
    Nothing,
}

impl Taken {
    pub fn of(excluded: &[String], files: &[mdm_torrent::FileEntry]) -> Taken {
        let all = files.iter().filter(|f| !f.padding).count();
        let chosen: Vec<usize> = Excluded::new(excluded)
            .chosen(files)
            .into_iter()
            .enumerate()
            .filter_map(|(i, on)| on.then_some(i))
            .collect();
        match all - chosen.len() {
            0 => Taken::All,
            _ if chosen.is_empty() => Taken::Nothing,
            out => Taken::Some(chosen, out),
        }
    }

    /// The files for `TorrentAdd::files` (None: all of them) and how many are left out; None
    /// when none is left.
    pub fn files(self) -> Option<(Option<Vec<usize>>, usize)> {
        match self {
            Taken::All => Some((None, 0)),
            Taken::Some(files, out) => Some((Some(files), out)),
            Taken::Nothing => None,
        }
    }
}

/// The event log's line of a torrent added without `out` of its files (none: no line).
pub fn note(out: usize) -> Option<String> {
    (out > 0).then(|| {
        crate::i18n::tn(
            out as u64,
            // i18n: event log entry of a torrent added without asking (an RSS rule, the watched folder, a magnet link): {n} of its files have a name listed in Add torrent → Excluded names and are not downloaded
            "{n} file left out: its name is in Excluded file names",
            "{n} files left out: their names are in Excluded file names",
        )
    })
}

/// Why a torrent wasn't added, inside "{file} was not added: {error}".
pub fn nothing_left() -> &'static str {
    // i18n: why a torrent wasn't added without asking: every one of its files has a name listed in Add torrent → Excluded names
    crate::i18n::t("every file of it is an excluded name")
}

/// The files `names` leaves out of a magnet link sent straight to a debrid account, for the
/// service's list of them (None: no names).
pub fn skip(names: &[String]) -> Option<mdm_debrid::torrents::Skip> {
    if names.is_empty() {
        return None;
    }
    let ex = Excluded::new(names);
    Some(mdm_debrid::torrents::Skip::new(move |path| {
        ex.excludes(std::path::Path::new(path))
    }))
}

/// The settings' list, read once each time it changes: the windows over a torrent's files ask
/// for it each frame.
#[derive(Default)]
pub struct Kept {
    names: Vec<String>,
    read: Arc<Excluded>,
}

impl Kept {
    pub fn of(&mut self, names: &[String]) -> Arc<Excluded> {
        if self.names != names {
            self.names = names.to_vec();
            self.read = Arc::new(Excluded::new(names));
        }
        self.read.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|s| s.to_string()).collect()
    }

    fn file(path: &str, padding: bool) -> mdm_torrent::FileEntry {
        mdm_torrent::FileEntry {
            path: path.into(),
            size: 1,
            padding,
        }
    }

    #[test]
    fn a_torrent_added_without_asking_leaves_the_named_files_out() {
        let files = [
            file("film.mkv", false),
            file(".pad/0", true),
            file("film.mkv.lnk", false),
            file("Sample/film.mkv", false),
        ];
        let of = |lines: &[&str]| Taken::of(&names(lines), &files);
        // No list, or none of its names here: every file (padding files aren't one left out).
        assert_eq!(of(&[]), Taken::All);
        assert_eq!(of(&["*.exe"]), Taken::All);
        assert_eq!(of(&["*.lnk"]), Taken::Some(vec![0, 3], 1));
        assert_eq!(of(&["*.lnk", "sample/*"]), Taken::Some(vec![0], 2));
        assert_eq!(of(&["film*"]), Taken::Nothing);
        assert_eq!(of(&["film*"]).files(), None);
        assert_eq!(of(&[]).files(), Some((None, 0)));
        assert_eq!(of(&["*.lnk"]).files(), Some((Some(vec![0, 3]), 1)));
        assert_eq!(note(0), None);
        assert!(note(2).is_some_and(|n| n.contains('2')));
    }

    #[test]
    fn the_list_is_read_again_only_when_it_changes() {
        let mut kept = Kept::default();
        let one = kept.of(&names(&["*.lnk"]));
        assert!(Arc::ptr_eq(&one, &kept.of(&names(&["*.lnk"]))));
        let two = kept.of(&names(&["*.exe"]));
        assert!(!Arc::ptr_eq(&one, &two));
        assert!(two.excludes(std::path::Path::new("a.exe")));
        assert!(!two.excludes(std::path::Path::new("a.lnk")));
        assert!(!kept.of(&[]).excludes(std::path::Path::new("a.exe")));
    }
}
