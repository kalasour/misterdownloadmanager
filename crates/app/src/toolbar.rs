//! The main window's toolbar as the user wants it (View → Toolbar, #2741, #1566): which buttons
//! it shows and in what order, large or small icons, their text under them, beside them or not
//! at all, or no toolbar. [`Layout`] is what the settings keep, [`Customize`] the window that
//! changes it. chrome.rs draws the band, `toolbarmenu.rs` has its menus.
//!
//! Buttons are saved by name, never by place: a button a later version adds isn't in a saved
//! choice, and takes its standard place in it ([`Layout::shown_buttons`]); one this version
//! doesn't know is kept for the version that does.

use egui::{Pos2, Rect, pos2, vec2};
use serde::{Deserialize, Deserializer, Serialize};

use crate::dialogs::{self, Outcome};
use crate::icons::Icon;
use crate::winui::{self, ButtonKind, r};

/// Every button there is, in the standard order: the name it is saved under (never changed), its
/// icon and its English label (the "toolbar" texts, `App::toolbar_buttons`; a test holds the two
/// together). A new button goes where it should stand among them.
pub const STANDARD: [(&str, Icon, &str); 13] = [
    ("add-url", Icon::AddUrl, "Add URL"),
    ("add-torrent", Icon::AddTorrent, "Add Torrent"),
    ("resume", Icon::Resume, "Resume"),
    ("stop", Icon::Stop, "Stop"),
    ("stop-all", Icon::StopAll, "Stop All"),
    ("delete", Icon::Delete, "Delete"),
    (
        "delete-completed",
        Icon::DeleteCompleted,
        "Delete Completed",
    ),
    ("delete-missing", Icon::DeleteMissing, "Delete Missing"),
    ("options", Icon::Options, "Options"),
    ("scheduler", Icon::Scheduler, "Scheduler"),
    ("start-queue", Icon::StartQueue, "Start Queue"),
    ("stop-queue", Icon::StopQueue, "Stop Queue"),
    ("preview", Icon::PreviewPane, "Preview"),
];

/// The preview pane's toggle in [`STANDARD`]: a button that stays pushed in, at the toolbar's
/// far end while it is the last one.
pub const PREVIEW: usize = STANDARD.len() - 1;

/// Where a button's text is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Text {
    #[default]
    Under,
    Beside,
    /// No text: the button's name shows on hover.
    None,
}

/// How the toolbar's buttons look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub small: bool,
    pub text: Text,
}

/// The toolbar as the settings keep it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// View → Toolbar → Show toolbar.
    pub shown: bool,
    pub small: bool,
    #[serde(deserialize_with = "or_standard")]
    pub text: Text,
    /// The buttons by name, in order, each shown or not. Empty: the standard ones.
    #[serde(deserialize_with = "or_standard")]
    pub buttons: Vec<(String, bool)>,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            shown: true,
            small: false,
            text: Text::Under,
            buttons: Vec::new(),
        }
    }
}

/// A value this version can't read (a later one's, a file edited by hand) is the standard one:
/// the toolbar never costs anyone their settings.
pub fn or_standard<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(
    d: D,
) -> Result<T, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// Puts button `b` where it stands in [`STANDARD`] among the buttons `shown`: after the nearest
/// one before it there, else before the nearest one after it. Returns its place.
fn place(shown: &mut Vec<usize>, b: usize) -> usize {
    let at = (0..b)
        .rev()
        .find_map(|k| shown.iter().position(|s| *s == k).map(|p| p + 1))
        .or_else(|| (b + 1..STANDARD.len()).find_map(|k| shown.iter().position(|s| *s == k)))
        .unwrap_or(shown.len());
    shown.insert(at, b);
    at
}

fn known(name: &str) -> Option<usize> {
    STANDARD.iter().position(|(n, ..)| *n == name)
}

impl Layout {
    /// The buttons that show, in order, by their place in [`STANDARD`] (whether the toolbar
    /// itself shows or not). A button the saved choice doesn't name is a later version's: it
    /// takes its standard place, unless every button was taken off.
    pub fn shown_buttons(&self) -> Vec<usize> {
        let mut named = [false; STANDARD.len()];
        let mut shown = Vec::new();
        for (name, on) in &self.buttons {
            if let Some(b) = known(name)
                && !std::mem::replace(&mut named[b], true)
                && *on
            {
                shown.push(b);
            }
        }
        if shown.is_empty() && named.contains(&true) {
            return shown;
        }
        for (b, _) in named.iter().enumerate().filter(|(_, n)| !**n) {
            place(&mut shown, b);
        }
        shown
    }

    /// Shows `shown`, in that order. The standard ones are kept as no choice at all, so they
    /// stay the standard ones of the version that runs.
    pub fn set_buttons(&mut self, shown: &[usize]) {
        let later: Vec<(String, bool)> = self
            .buttons
            .iter()
            .filter(|(name, _)| known(name).is_none())
            .cloned()
            .collect();
        self.buttons.clear();
        if shown.iter().copied().eq(0..STANDARD.len()) {
            return;
        }
        let name = |b: usize| STANDARD[b].0.to_owned();
        self.buttons.extend(shown.iter().map(|b| (name(*b), true)));
        self.buttons.extend(
            (0..STANDARD.len())
                .filter(|b| !shown.contains(b))
                .map(|b| (name(b), false)),
        );
        self.buttons.extend(later);
    }

    /// How the toolbar looks; None while there is none (turned off, or without a button).
    pub fn look(&self) -> Option<Look> {
        (self.shown && !self.shown_buttons().is_empty()).then_some(Look {
            small: self.small,
            text: self.text,
        })
    }

    /// View → Toolbar → Show toolbar. Turned on with every button taken off, the standard ones
    /// come back: there would be nothing to see.
    pub fn toggle(&mut self) {
        if self.look().is_some() {
            self.shown = false;
        } else {
            self.shown = true;
            if self.shown_buttons().is_empty() {
                self.set_buttons(&Vec::from_iter(0..STANDARD.len()));
            }
        }
    }
}

/// Button `b`'s name, translated, as the toolbar writes it.
fn label(b: usize) -> &'static str {
    crate::i18n::tc("toolbar", STANDARD[b].2)
}

/// The saved buttons in words, for the import review (settingsnames.rs): the ones that show.
pub fn in_words(v: &serde_json::Value) -> Option<String> {
    let layout = Layout {
        buttons: serde_json::from_value(v.clone()).ok()?,
        ..Default::default()
    };
    let shown = layout.shown_buttons();
    if shown.is_empty() {
        return Some(crate::i18n::t("(none)").to_owned());
    }
    Some(shown.into_iter().map(label).collect::<Vec<_>>().join(", "))
}

// ---- the window ----------------------------------------------------------------------------------

const WINDOW: &str = "customize-toolbar";
/// A row of its lists: a 16 px icon and the button's name.
const ROW: f32 = 20.0;
const LIST_W: f32 = 176.0;
const LIST_Y: f32 = 28.0;
/// Every button there is, without a scroll bar, its frame and a pixel each side.
const LIST_H: f32 = ROW * STANDARD.len() as f32 + 4.0;
const ICONS_Y: f32 = LIST_Y + LIST_H + 12.0;
const TEXT_Y: f32 = ICONS_Y + 27.0;
const BUTTONS_Y: f32 = TEXT_Y + 35.0;

/// "Customize toolbar" (View → Toolbar → Customize..., a right-click on the toolbar): the
/// buttons that can be added at the left, the ones that show at the right in their order, and
/// how they look. A button goes from one list to the other by Add and Remove, a double-click or
/// Space (Delete takes one off); Move up, Move down, Alt+Up, Alt+Down or a drag give it its
/// place. Works on a copy until OK; Reset puts the standard toolbar in the copy.
pub struct Customize {
    layout: Layout,
    shown: Vec<usize>,
    off_rows: winui::RowList,
    on_rows: winui::RowList,
    /// The list of the buttons that show had the keys last pass: Alt+Up and Alt+Down are its.
    on_focused: bool,
    /// The row being dragged in it.
    dragged: Option<usize>,
    /// The two columns of buttons, as wide as their longest label in this language (measured as
    /// the window is drawn: a new window is hidden until its second frame).
    mid_w: f32,
    side_w: f32,
    focus_requested: bool,
}

impl Customize {
    pub fn new(layout: &Layout) -> Self {
        let mut on_rows = winui::RowList::default();
        on_rows.reorderable = true;
        on_rows.selected = Some(0);
        let mut off_rows = winui::RowList::default();
        off_rows.selected = Some(0);
        let mut c = Customize {
            shown: layout.shown_buttons(),
            layout: layout.clone(),
            off_rows,
            on_rows,
            on_focused: false,
            dragged: None,
            mid_w: 75.0,
            side_w: 95.0,
            focus_requested: false,
        };
        c.keep_selected();
        c
    }

    /// The buttons that don't show, in the standard order.
    fn off(&self) -> Vec<usize> {
        (0..STANDARD.len())
            .filter(|b| !self.shown.contains(b))
            .collect()
    }

    /// Each list's selection on a row it has (none when it is empty).
    fn keep_selected(&mut self) {
        let (on, off) = (self.shown.len(), STANDARD.len() - self.shown.len());
        for (rows, n) in [(&mut self.on_rows, on), (&mut self.off_rows, off)] {
            rows.selected = (n > 0).then(|| rows.selected.unwrap_or(0).min(n.saturating_sub(1)));
        }
    }

    /// The button at row `i` of the left list goes on the toolbar, at its standard place, and
    /// is selected there.
    fn add(&mut self, i: usize) {
        if let Some(b) = self.off().get(i) {
            self.on_rows.selected = Some(place(&mut self.shown, *b));
            self.keep_selected();
        }
    }

    /// The button at row `i` of the right list leaves the toolbar.
    fn remove(&mut self, i: usize) {
        if i < self.shown.len() {
            let b = self.shown.remove(i);
            self.off_rows.selected = self.off().iter().position(|o| *o == b);
            self.keep_selected();
        }
    }

    /// The button at row `from` goes to row `to`.
    fn move_to(&mut self, from: usize, to: usize) {
        if from < self.shown.len() && to < self.shown.len() {
            let b = self.shown.remove(from);
            self.shown.insert(to, b);
            self.on_rows.selected = Some(to);
        }
    }

    /// The selected button one place up (`-1`) or down (`1`), when it can go.
    fn shift(&mut self, by: isize) {
        if let Some(i) = self.on_rows.selected
            && let Some(to) = i.checked_add_signed(by)
        {
            self.move_to(i, to);
        }
    }

    fn reset(&mut self) {
        let later = std::mem::take(&mut self.layout.buttons);
        self.layout = Layout {
            buttons: later,
            ..Default::default()
        };
        self.shown = (0..STANDARD.len()).collect();
        self.on_rows.selected = Some(0);
        self.keep_selected();
    }

    /// What OK keeps. The toolbar shows from then on: its buttons were just chosen.
    fn done(&self) -> Layout {
        let mut layout = self.layout.clone();
        layout.set_buttons(&self.shown);
        layout.shown = true;
        layout
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Layout> {
        let on_x = 11.0 + LIST_W + 10.0 + self.mid_w + 10.0;
        let side_x = on_x + LIST_W + 11.0;
        let right = side_x + self.side_w;
        let out = dialogs::window(
            ctx,
            WINDOW,
            // i18n: title of the window where the main toolbar's buttons are chosen and put in order
            "Customize toolbar",
            [right + 11.0, BUTTONS_Y + 32.0],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                // i18n: button, Customize toolbar: puts the button chosen in the left list on the toolbar
                const ADD: &str = crate::i18n::mark("Add");
                // i18n: button, Customize toolbar: takes the button chosen in the right list off the toolbar
                const REMOVE: &str = crate::i18n::mark("Remove");
                const UP: &str = crate::i18n::mark("Move up");
                const DOWN: &str = crate::i18n::mark("Move down");
                const RESET: &str = crate::i18n::mark("Reset");
                let widest = |labels: &[&str], least: f32| {
                    labels
                        .iter()
                        .map(|l| winui::button_width(&p, l, least))
                        .fold(least, f32::max)
                };
                let (mid_w, side_w) = (
                    widest(&[ADD, REMOVE], 75.0),
                    widest(&[UP, DOWN, RESET], 95.0),
                );
                if (mid_w, side_w) != (self.mid_w, self.side_w) {
                    (self.mid_w, self.side_w) = (mid_w, side_w);
                    ui.ctx().request_repaint();
                }
                // Taken before the list sees them: plain Up and Down are its own.
                if self.on_focused {
                    let (up, down) = ui.input_mut(|i| {
                        (
                            i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp),
                            i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown),
                        )
                    });
                    if up {
                        self.shift(-1);
                    }
                    if down {
                        self.shift(1);
                    }
                }

                // The buttons that can be added.
                // i18n: Customize toolbar: over the list of the buttons that are not on the toolbar
                let off_title = crate::i18n::t("Available buttons");
                caption(ui, o, 11.0, off_title);
                let off = self.off();
                let ev = list(
                    ui,
                    o,
                    11.0,
                    "toolbar-off",
                    off_title,
                    &off,
                    &mut self.off_rows,
                );
                if let Some(i) = ev.space.or(ev.double_clicked) {
                    self.add(i);
                }
                let mid_x = 11.0 + LIST_W + 10.0;
                let selected = self.off_rows.selected;
                if push(
                    ui,
                    o,
                    mid_x,
                    LIST_Y + 96.0,
                    self.mid_w,
                    ADD,
                    selected.is_some(),
                ) && let Some(i) = selected
                {
                    self.add(i);
                }
                let selected = self.on_rows.selected;
                if push(
                    ui,
                    o,
                    mid_x,
                    LIST_Y + 123.0,
                    self.mid_w,
                    REMOVE,
                    selected.is_some(),
                ) && let Some(i) = selected
                {
                    self.remove(i);
                }

                // The ones that show.
                // i18n: Customize toolbar: over the list of the buttons the toolbar shows, in their order
                let on_title = crate::i18n::t("Buttons on the toolbar");
                caption(ui, o, on_x, on_title);
                let on = self.shown.clone();
                let ev = list(ui, o, on_x, "toolbar-on", on_title, &on, &mut self.on_rows);
                self.on_focused = ev.focused;
                self.dragged = ev.drag_started.or(self.dragged);
                if let Some(slot) = ev.dropped_before
                    && let Some(from) = self.dragged
                {
                    self.move_to(from, if slot > from { slot - 1 } else { slot });
                } else if let Some(i) = ev.space.or(ev.double_clicked).or(ev.delete) {
                    self.remove(i);
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    self.dragged = None;
                }
                let at = self.on_rows.selected;
                let n = self.shown.len();
                if push(
                    ui,
                    o,
                    side_x,
                    LIST_Y,
                    self.side_w,
                    UP,
                    at.is_some_and(|i| i > 0),
                ) {
                    self.shift(-1);
                }
                let can_down = at.is_some_and(|i| i + 1 < n);
                if push(ui, o, side_x, LIST_Y + 27.0, self.side_w, DOWN, can_down) {
                    self.shift(1);
                }
                if push(ui, o, side_x, LIST_Y + 62.0, self.side_w, RESET, true) {
                    self.reset();
                }

                // How they look.
                // i18n: Customize toolbar: before the choice Large / Small, the size of the toolbar's icons
                let icons_label = crate::i18n::t("Icons:");
                // i18n: Customize toolbar: before the choice of where a toolbar button's text is
                let text_label = crate::i18n::t("Text:");
                const SIZES: [&str; 2] = [
                    // i18n: Customize toolbar: the size of the toolbar's icons
                    crate::i18n::mark("Large"),
                    // i18n: Customize toolbar: the size of the toolbar's icons
                    crate::i18n::mark("Small"),
                ];
                const TEXTS: [&str; 3] = [
                    // i18n: Customize toolbar: where a button's text is
                    crate::i18n::mark("Under the icons"),
                    // i18n: Customize toolbar: where a button's text is
                    crate::i18n::mark("Beside the icons"),
                    // i18n: Customize toolbar: the buttons show their icon alone
                    crate::i18n::mark("No text"),
                ];
                let field_x = [icons_label, text_label]
                    .iter()
                    .map(|l| 11.0 + winui::text_width_font(&p, winui::tahoma(), l) + 8.0)
                    .fold(60.0, f32::max)
                    .ceil();
                let items: Vec<&str> = SIZES.iter().chain(&TEXTS).copied().collect();
                let combo_w = winui::combo_fit_width(&p, &items, 130.0, 220.0);
                // Each caption just before its list: a screen reader names the list by it.
                let caption = |y: f32, l: &str| {
                    winui::text(&p, o.x + 11.0, o.y + y + 14.0, l, winui::TEXT());
                };
                caption(ICONS_Y, icons_label);
                let small = usize::from(self.layout.small);
                let sizes = r(o, field_x, ICONS_Y, combo_w, 21.0);
                if let Some(i) = winui::combo_light(ui, sizes, &SIZES, small, true, "toolbar-size")
                {
                    self.layout.small = i == 1;
                }
                caption(TEXT_Y, text_label);
                const PLACES: [Text; 3] = [Text::Under, Text::Beside, Text::None];
                let text = PLACES
                    .iter()
                    .position(|t| *t == self.layout.text)
                    .unwrap_or(0);
                let texts = r(o, field_x, TEXT_Y, combo_w, 21.0);
                if let Some(i) = winui::combo_light(ui, texts, &TEXTS, text, true, "toolbar-text") {
                    self.layout.text = PLACES[i];
                }

                let ok = winui::button(
                    ui,
                    r(o, right - 157.0, BUTTONS_Y, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                let cancel = winui::button(
                    ui,
                    r(o, right - 73.0, BUTTONS_Y, 73.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    Outcome::Done(self.done())
                } else {
                    Outcome::Open
                }
            },
        );
        if matches!(out, Outcome::Open)
            && !self.focus_requested
            && dialogs::focus_when_shown(ctx, WINDOW)
        {
            dialogs::focus(ctx, dialogs::dialog_viewport(WINDOW));
            self.focus_requested = true;
        }
        out
    }
}

/// The window, open already, to the front.
pub fn raise(ctx: &egui::Context) {
    dialogs::raise(ctx, dialogs::dialog_viewport(WINDOW));
}

/// A list's title, "..." and whole on hover where a translation is wider than the list.
fn caption(ui: &mut egui::Ui, o: Pos2, x: f32, title: &str) {
    let p = ui.painter().clone();
    let (x, y) = (o.x + x, o.y + 20.0);
    winui::fit(
        ui,
        &p,
        x,
        y,
        title,
        winui::TEXT(),
        x + LIST_W,
        ("toolbar-title", title),
    );
}

/// One of the two lists: `buttons` with their icons and names.
fn list(
    ui: &mut egui::Ui,
    o: Pos2,
    x: f32,
    id: &'static str,
    name: &'static str,
    buttons: &[usize],
    rows: &mut winui::RowList,
) -> winui::RowEvents {
    rows.name = name;
    let ev = winui::row_list(
        ui,
        id,
        r(o, x, LIST_Y, LIST_W, LIST_H),
        buttons.len(),
        ROW,
        rows,
        |ui, clip, i, row, look| {
            let b = buttons[i];
            let icon =
                Rect::from_min_size(pos2(row.left() + 4.0, row.top() + 2.0), vec2(16.0, 16.0));
            // Placed, not mirrored: an icon keeps its look.
            STANDARD[b]
                .1
                .image_at(true, 16.0 * ui.pixels_per_point())
                .paint_at(ui, winui::rect(icon));
            look.name = label(b).to_owned();
            winui::fit(
                ui,
                clip,
                row.left() + 26.0,
                row.top() + 14.0,
                label(b),
                look.ink,
                row.right() - 4.0,
                (id, b),
            );
        },
    );
    if ev.focused {
        rows.type_to(ui, id, buttons.len(), |i| label(buttons[i]).to_owned());
    }
    ev
}

/// A push button, greyed unless `on`; whether it was clicked.
fn push(ui: &mut egui::Ui, o: Pos2, x: f32, y: f32, w: f32, label: &str, on: bool) -> bool {
    let kind = if on {
        ButtonKind::Normal
    } else {
        ButtonKind::Disabled
    };
    winui::button(ui, r(o, x, y, w, 21.0), label, kind, false, None).clicked() && on
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    const ALL: usize = STANDARD.len();

    fn read(v: serde_json::Value) -> Settings {
        serde_json::from_value(v).unwrap()
    }

    fn names(shown: &[usize]) -> Vec<&'static str> {
        shown.iter().map(|b| STANDARD[*b].0).collect()
    }

    /// Settings of 0.6.1, which know nothing of the toolbar, keep the classic one.
    #[test]
    fn settings_from_before_have_the_standard_toolbar() {
        let s = read(serde_json::json!({ "preview_pane": true, "speed_limit_kb": 42 }));
        assert_eq!(s.toolbar, Layout::default());
        assert_eq!(s.toolbar.look(), Some(Look::default()));
        assert_eq!(s.toolbar.shown_buttons(), Vec::from_iter(0..ALL));
        assert_eq!((s.preview_pane, s.speed_limit_kb), (true, 42));
    }

    /// Any choice of buttons in any order comes back from the settings file as it was.
    #[test]
    fn a_choice_survives_a_restart() {
        // Every rotation of the buttons, cut at every length: 169 choices.
        for turn in 0..ALL {
            for n in 0..=ALL {
                let shown: Vec<usize> = (0..n).map(|k| (k * 5 + turn) % ALL).collect();
                let mut s = Settings::default();
                s.toolbar.small = n % 2 == 0;
                s.toolbar.text = [Text::Under, Text::Beside, Text::None][n % 3];
                s.toolbar.set_buttons(&shown);
                let again = read(serde_json::to_value(&s).unwrap());
                assert_eq!(again.toolbar, s.toolbar);
                assert_eq!(again.toolbar.shown_buttons(), shown);
                assert_eq!(again.toolbar.look().is_some(), n > 0);
            }
        }
    }

    /// A button added by a later version (here: one the file doesn't name) takes its standard
    /// place among those kept, whatever their order; with every button taken off it stays off.
    #[test]
    fn a_new_button_takes_its_place_in_a_chosen_order() {
        let with = |names: &[(&str, bool)]| Layout {
            buttons: names.iter().map(|(n, on)| ((*n).to_owned(), *on)).collect(),
            ..Default::default()
        };
        let every_but = |new: &str, first: &[&str]| {
            let rest = STANDARD
                .iter()
                .map(|s| s.0)
                .filter(|n| *n != new && !first.contains(n));
            let on = first.iter().map(|n| (*n, true));
            with(&Vec::from_iter(on.chain(rest.map(|n| (n, false)))))
        };
        // Resume before Add URL; "stop" is new: after Resume, its nearest one before.
        let l = every_but("stop", &["resume", "add-url", "preview"]);
        assert_eq!(
            names(&l.shown_buttons()),
            ["resume", "stop", "add-url", "preview"]
        );
        // The very first one new: before the nearest after it.
        let l = every_but("add-url", &["options", "resume"]);
        assert_eq!(names(&l.shown_buttons()), ["options", "add-url", "resume"]);
        // Preview stays the last, at the toolbar's end.
        let l = every_but("stop-queue", &["add-url", "preview"]);
        assert_eq!(
            names(&l.shown_buttons()),
            ["add-url", "stop-queue", "preview"]
        );
        assert!(every_but("stop", &[]).shown_buttons().is_empty());
    }

    /// Names no button of this version has (a later version's), names said twice and values of
    /// another kind cost neither the toolbar nor the other settings.
    #[test]
    fn a_file_it_cant_read_whole_is_no_harm() {
        let s = read(serde_json::json!({
            "speed_limit_kb": 42,
            "toolbar": {
                "small": true,
                "text": "above",
                "buttons": [["later", true], ["stop", true], ["stop", false], ["resume", true]],
            },
        }));
        assert!(s.toolbar.small && s.toolbar.shown);
        assert_eq!(s.toolbar.text, Text::Under);
        let shown = s.toolbar.shown_buttons();
        let kept: Vec<&str> = names(&shown)
            .into_iter()
            .filter(|n| ["stop", "resume"].contains(n))
            .collect();
        assert_eq!(kept, ["stop", "resume"]);
        // The later version's button is still named once this one saved its own choice.
        let mut l = s.toolbar;
        l.set_buttons(&[2, 0]);
        assert!(l.buttons.contains(&("later".to_owned(), true)));
        assert_eq!(l.shown_buttons(), [2, 0]);

        for broken in [
            serde_json::json!({ "speed_limit_kb": 42, "toolbar": "none" }),
            serde_json::json!({ "speed_limit_kb": 42, "toolbar": { "buttons": 3 } }),
            serde_json::json!({ "speed_limit_kb": 42, "toolbar": { "shown": "yes" } }),
        ] {
            let s = read(broken);
            assert_eq!(s.toolbar, Layout::default());
            assert_eq!(s.speed_limit_kb, 42);
        }
    }

    /// The window's moves: off and on again puts a button back where it was, the ends hold, and
    /// Reset then OK is no choice at all.
    #[test]
    fn the_window_adds_removes_and_moves() {
        let layout = Layout {
            small: true,
            ..Layout::default()
        };
        let mut c = Customize::new(&layout);
        assert!(c.off().is_empty());
        assert_eq!(c.off_rows.selected, None);
        c.remove(5);
        assert_eq!(names(&c.off()), ["delete"]);
        assert_eq!(
            (c.on_rows.selected, c.off_rows.selected),
            (Some(0), Some(0))
        );
        c.add(0);
        assert_eq!(c.shown, Vec::from_iter(0..ALL));
        assert_eq!(
            c.on_rows.selected,
            Some(5),
            "the button put back is selected"
        );

        c.on_rows.selected = Some(0);
        c.shift(-1);
        assert_eq!(c.shown[0], 0, "the first stays the first");
        c.shift(1);
        assert_eq!(
            (&c.shown[..3], c.on_rows.selected),
            (&[1, 0, 2][..], Some(1))
        );
        c.on_rows.selected = Some(ALL - 1);
        c.shift(1);
        assert_eq!(c.shown[ALL - 1], PREVIEW, "the last stays the last");
        c.move_to(ALL - 1, 0);
        assert_eq!(c.shown[0], PREVIEW);
        let done = c.done();
        assert_eq!(done.shown_buttons(), c.shown);
        assert!(done.small);

        while !c.shown.is_empty() {
            c.remove(0);
        }
        assert_eq!(c.on_rows.selected, None);
        assert_eq!(c.done().look(), None, "no button, no toolbar");
        c.reset();
        assert_eq!(c.done(), Layout::default());
    }

    /// The window opens in every pass without an error, Escape leaves it and Enter keeps it.
    #[test]
    fn the_window_draws_and_answers_the_keys() {
        let ctx = egui::Context::default();
        let pass = |c: &mut Customize, key: Option<egui::Key>| {
            let events = key
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .into_iter()
                .collect();
            let input = egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
                ..Default::default()
            };
            let mut answer = None;
            let mut out = ctx.run_ui(input, |ui| answer = Some(c.show(ui.ctx())));
            out.textures_delta.clear();
            answer.unwrap()
        };
        let mut c = Customize::new(&Layout::default());
        c.remove(0);
        for _ in 0..3 {
            assert!(matches!(pass(&mut c, None), Outcome::Open));
        }
        assert!(matches!(
            pass(&mut c, Some(egui::Key::Escape)),
            Outcome::Closed
        ));
        let mut c = Customize::new(&Layout::default());
        c.remove(0);
        assert!(matches!(pass(&mut c, None), Outcome::Open));
        match pass(&mut c, Some(egui::Key::Enter)) {
            Outcome::Done(l) => assert_eq!(l.shown_buttons(), Vec::from_iter(1..ALL)),
            _ => panic!("Enter keeps it"),
        }
    }
}
