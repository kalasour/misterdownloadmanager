//! Torrent settings → General → Watched folder... (#2738): what is done with the .torrent files
//! of the watched folder (torrentwatch.rs) and their torrents. A window of its own, over
//! Torrent settings, as Banned peers and Own trackers are; a phone has the same as rows.

use std::path::Path;

use egui::pos2;

use crate::dialogs::{Outcome, window};
use crate::torrentdlg::Net;
use crate::torrentwatch::{AFTER, After};
use crate::winui::{self, ButtonKind, r};

const WIDTH: f32 = 460.0;
const HEIGHT: f32 = 232.0;

/// The caption before what becomes of the .torrent (the phone's row has it too).
pub const AFTER_CAPTION: &str =
    // i18n: Torrent settings → Watched folder: before the choice of what becomes of the .torrent file once its torrent is added ("Stays where it is", "Goes to the Recycle Bin")
    crate::i18n::mark("Once added, the .torrent file:");

/// A choice's place in [`AFTER`] (one this system hasn't: the first, nothing done).
pub fn after_index(after: After) -> usize {
    AFTER.iter().position(|(a, _)| *a == after).unwrap_or(0)
}

pub struct WatchBox {
    save: String,
    later: bool,
    after: After,
    /// The watched folder and whether its files are added without asking, as Torrent settings
    /// has them now.
    dir: String,
    quiet: bool,
    bins: crate::trash::Bins,
}

impl WatchBox {
    pub fn new(net: &Net) -> Self {
        WatchBox {
            save: net.watch_save.clone(),
            later: net.watch_later,
            after: net.watch_after,
            dir: net.watch_dir.trim().to_owned(),
            quiet: net.watch_quiet,
            bins: Default::default(),
        }
    }

    /// OK took it.
    pub fn apply(&self, net: &mut Net) {
        net.watch_save = self.save.trim().to_owned();
        net.watch_later = self.later;
        net.watch_after = self.after;
    }

    /// The line at the bottom, and whether it is a problem.
    fn note(&mut self) -> (&'static str, bool) {
        if crate::torrentwatch::gone(&self.dir) {
            // i18n: Torrent settings → Watched folder: the folder was deleted, or its drive or server isn't connected
            let s = crate::i18n::t("The folder isn't there now. MDM looks for it again by itself.");
            return (s, true);
        }
        let file = Path::new(&self.dir).join("x.torrent");
        if self.after == After::Bin && !self.bins.take(&file, mdm_torrent::MAX_TORRENT_FILE) {
            let s = if cfg!(windows) {
                // i18n: Torrent settings → Watched folder, with "Goes to the Recycle Bin" chosen: the watched folder is on a network or removable drive, or the bin is off
                crate::i18n::t("This folder has no Recycle Bin, so its .torrent files stay.")
            } else {
                // i18n: Torrent settings → Watched folder, with "Goes to the Trash" chosen (macOS, Linux): the watched folder is on a network drive or another disk
                crate::i18n::t("This folder has no Trash, so its .torrent files stay.")
            };
            return (s, true);
        }
        // i18n: Torrent settings → Watched folder, under "Once added, the .torrent file"
        let s = crate::i18n::t(
            "A torrent already in the list counts as added. A .torrent file you don't add stays as it is.",
        );
        (s, false)
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        window(
            ctx,
            "watched-folder",
            crate::i18n::t("Watched folder"),
            [WIDTH, HEIGHT],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let right = o.x + WIDTH - 14.0;
                let wide = WIDTH - 28.0;
                winui::fit(
                    ui,
                    &p,
                    o.x + 14.0,
                    o.y + 24.0,
                    crate::i18n::t("Save to:"),
                    winui::TEXT(),
                    right,
                    ("watched-folder", 1),
                );
                winui::folder_box(
                    ui,
                    r(o, 14.0, 30.0, wide, 22.0),
                    &mut self.save,
                    "torrent-watch-save",
                    Some(crate::i18n::t("(the Torrents category's folder)")),
                );
                // Add torrent has its own Download Now and Later.
                winui::checkbox_until(
                    ui,
                    pos2(o.x + 14.0, o.y + 62.0),
                    &mut self.later,
                    "Add them without starting them",
                    self.quiet,
                    Some(right),
                );
                winui::fit(
                    ui,
                    &p,
                    o.x + 14.0,
                    o.y + 102.0,
                    crate::i18n::t(AFTER_CAPTION),
                    winui::TEXT(),
                    right,
                    ("watched-folder", 2),
                );
                let labels: Vec<&str> = AFTER.iter().map(|(_, l)| *l).collect();
                if let Some(i) = winui::combo_light_named(
                    ui,
                    r(o, 14.0, 108.0, wide, 21.0),
                    &labels,
                    after_index(self.after),
                    true,
                    "torrent-watch-after",
                    AFTER_CAPTION,
                ) {
                    self.after = AFTER[i].0;
                }
                let (note, problem) = self.note();
                let color = if problem {
                    winui::ERROR()
                } else {
                    winui::MUTED()
                };
                // Three lines' room, for a long translation.
                let mark = crate::icons::Mark::of_ink(color);
                let x = winui::note_mark(ui, &p, o.x + 14.0, o.y + 150.0, mark);
                winui::paragraph_until(
                    ui,
                    &p,
                    x,
                    o.y + 150.0,
                    note,
                    color,
                    right,
                    o.y + 190.0,
                    14.0,
                );
                let (ok_at, cancel_at) = (
                    r(o, WIDTH - 172.0, HEIGHT - 32.0, 77.0, 21.0),
                    r(o, WIDTH - 89.0, HEIGHT - 32.0, 77.0, 21.0),
                );
                let ok = winui::button(ui, ok_at, "OK", ButtonKind::Default, false, None).clicked();
                let cancel =
                    winui::button(ui, cancel_at, "Cancel", ButtonKind::Normal, false, None)
                        .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        )
    }
}
