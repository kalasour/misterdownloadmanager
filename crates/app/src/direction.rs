//! Which way the windows are laid out (#2741): as the interface language is written, or always
//! left to right, or always right to left (View → Layout direction; on a phone, Settings →
//! Layout direction).
//!
//! Two questions, each with its own answer:
//!
//! - [`crate::i18n::rtl`]: is the interface's *text* written right to left? The language's alone:
//!   how a line's words, brackets and file names are ordered.
//! - [`mirrored`]: are the *windows* laid out from the right? Where menus, panes, columns,
//!   buttons and a label's start are, and what the Left and Right keys do between them.
//!
//! They agree unless the person chose otherwise. Where they don't ([`against`]), a line of text
//! still starts at the layout's edge, but what is one text made of several parts runs the
//! text's way: a wrapped paragraph's lines, a sentence with a box in it, a line with links
//! ([`turned`]).

#[cfg(not(test))]
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// The layout's direction as chosen. Saved as a word; one this version doesn't know reads as
/// Automatic, so a newer MDM's settings still open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "&'static str")]
pub enum Layout {
    /// As the interface language is written.
    #[default]
    Automatic,
    LeftToRight,
    RightToLeft,
}

impl Layout {
    /// In the order they are offered.
    pub const ALL: [Layout; 3] = [Layout::Automatic, Layout::LeftToRight, Layout::RightToLeft];

    /// Its name, English (translated where it is shown).
    pub fn label(self) -> &'static str {
        match self {
            Layout::Automatic => crate::i18n::mark("Automatic"),
            // i18n: a choice of the layout's direction: menus, lists and buttons start at the left, as in English
            Layout::LeftToRight => crate::i18n::mark("Left to right"),
            // i18n: a choice of the layout's direction: menus, lists and buttons start at the right, as in Arabic
            Layout::RightToLeft => crate::i18n::mark("Right to left"),
        }
    }

    /// Whether windows are mirrored, for an interface whose text is right to left (`text_rtl`).
    pub fn mirrors(self, text_rtl: bool) -> bool {
        match self {
            Layout::Automatic => text_rtl,
            Layout::LeftToRight => false,
            Layout::RightToLeft => true,
        }
    }
}

impl From<String> for Layout {
    fn from(s: String) -> Self {
        match s.as_str() {
            "ltr" => Layout::LeftToRight,
            "rtl" => Layout::RightToLeft,
            _ => Layout::Automatic,
        }
    }
}

impl From<Layout> for &'static str {
    fn from(l: Layout) -> Self {
        match l {
            Layout::Automatic => "auto",
            Layout::LeftToRight => "ltr",
            Layout::RightToLeft => "rtl",
        }
    }
}

/// The choice in use ([`set`]), as its place in [`Layout::ALL`].
#[cfg(not(test))]
static CHOSEN: AtomicU8 = AtomicU8::new(0);

/// Lays every window out as `layout` says from its next frame on.
#[cfg(not(test))]
pub fn set(layout: Layout) {
    let at = Layout::ALL.iter().position(|l| *l == layout).unwrap_or(0);
    CHOSEN.store(at as u8, Ordering::Relaxed);
}

/// The choice in use.
#[cfg(not(test))]
pub fn chosen() -> Layout {
    Layout::ALL[usize::from(CHOSEN.load(Ordering::Relaxed)).min(2)]
}

/// In a test, the choice is its own thread's ([`Testing`]): tests run side by side, and one that
/// mirrors the windows must not turn another's.
#[cfg(test)]
pub fn set(layout: Layout) {
    if let Some((text, _)) = TEST.get() {
        TEST.set(Some((text, layout)));
    }
}

#[cfg(test)]
pub fn chosen() -> Layout {
    TEST.get().map_or(Layout::Automatic, |(_, layout)| layout)
}

/// Are the windows laid out from the right?
pub fn mirrored() -> bool {
    chosen().mirrors(crate::i18n::rtl())
}

/// Does the interface's text read the other way than its windows are laid out?
pub fn against() -> bool {
    crate::i18n::rtl() != mirrored()
}

/// Does `s`, a text of several parts or lines, run the other way than the windows are laid
/// out? Never while the layout follows the language; and an English address or error in an
/// Arabic interface laid out left to right runs with the layout.
pub fn turned(s: &str) -> bool {
    against() && crate::i18n::reads_rtl(s) != mirrored()
}

/// Where a part `w` wide at `x` of a text that spans `from` to `to` goes when the text is
/// [`turned`]: as far from its end as it was from its start.
pub fn turn(from: f32, to: f32, x: f32, w: f32) -> f32 {
    from + to - x - w
}

/// The lefts of two parts of one text, the first `first` wide, the second `second` wide and
/// `gap` after it (a figure and its unit), which starts at the layout's edge `x`. `s`: the text
/// whose letters say which way it runs.
pub fn parts_at(x: f32, first: f32, gap: f32, second: f32, s: &str) -> (f32, f32) {
    let left = if mirrored() {
        x - first - gap - second
    } else {
        x
    };
    // From the left: the first part, unless the text runs from the right.
    if mirrored() != turned(s) {
        (left + second + gap, left)
    } else {
        (left, left + first + gap)
    }
}

#[cfg(test)]
thread_local! {
    /// A test's own text direction and layout: the language and the choice are shared by every
    /// test.
    static TEST: std::cell::Cell<Option<(bool, Layout)>> = const { std::cell::Cell::new(None) };
}

/// The text direction a test set ([`Testing`]).
#[cfg(test)]
pub(crate) fn test_text_rtl() -> Option<bool> {
    TEST.get().map(|(text, _)| text)
}

/// An interface whose text is right to left or not, laid out as chosen, on this test's thread
/// while it lives.
#[cfg(test)]
pub(crate) struct Testing(());

#[cfg(test)]
impl Testing {
    pub(crate) fn new(text_rtl: bool, layout: Layout) -> Testing {
        TEST.set(Some((text_rtl, layout)));
        Testing(())
    }
}

#[cfg(test)]
impl Drop for Testing {
    fn drop(&mut self) {
        TEST.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARABIC: &str = "\u{62A}\u{646}\u{632}\u{64A}\u{644}"; // data

    /// Automatic is the language's own direction; the other two hold in every language.
    #[test]
    fn the_layout_follows_the_language_until_chosen() {
        for (text, layout, want) in [
            (false, Layout::Automatic, false),
            (true, Layout::Automatic, true),
            (true, Layout::LeftToRight, false),
            (false, Layout::LeftToRight, false),
            (false, Layout::RightToLeft, true),
            (true, Layout::RightToLeft, true),
        ] {
            let _t = Testing::new(text, layout);
            assert_eq!(mirrored(), want, "{text} {layout:?}");
            // The text's own direction never moves with the layout.
            assert_eq!(crate::i18n::rtl(), text);
            assert_eq!(crate::i18n::reads_rtl(ARABIC), text);
            assert_eq!(against(), text != want);
        }
    }

    /// Only a text that reads against the layout is turned, and none is in Automatic.
    #[test]
    fn a_text_is_turned_only_against_the_layout() {
        for text in [false, true] {
            let _t = Testing::new(text, Layout::Automatic);
            assert!(!turned(ARABIC) && !turned("English"));
        }
        {
            let _t = Testing::new(true, Layout::LeftToRight);
            assert!(turned(ARABIC));
            assert!(!turned("an English error"));
        }
        let _t = Testing::new(false, Layout::RightToLeft);
        assert!(turned("English"));
    }

    /// A figure and its unit: the unit after the figure as the text reads, both from the
    /// layout's edge.
    #[test]
    fn a_figure_and_its_unit_read_in_order() {
        let at = |text, layout, unit: &str| {
            let _t = Testing::new(text, layout);
            parts_at(100.0, 30.0, 6.0, 20.0, unit)
        };
        use Layout::{Automatic, LeftToRight, RightToLeft};
        assert_eq!(at(false, Automatic, "MB"), (100.0, 136.0));
        assert_eq!(at(true, Automatic, ARABIC), (70.0, 44.0));
        // Arabic from the left edge: the figure on the right of its unit.
        assert_eq!(at(true, LeftToRight, ARABIC), (126.0, 100.0));
        assert_eq!(at(true, LeftToRight, "MB"), (100.0, 136.0));
        // English to the right edge: the figure on the left of its unit.
        assert_eq!(at(false, RightToLeft, "MB"), (44.0, 80.0));
    }

    /// 0.6.1's settings have no such choice: Automatic, as they looked. A choice is kept over a
    /// restart, and a word of a newer MDM doesn't cost the settings.
    #[test]
    fn the_choice_is_kept_and_old_settings_read() {
        use crate::settings::Settings;
        let read = |v: serde_json::Value| serde_json::from_value::<Settings>(v).unwrap();
        let old = read(serde_json::json!({ "language": "ar" }));
        assert_eq!(old.layout_direction, Layout::Automatic);
        for layout in Layout::ALL {
            let s = Settings {
                layout_direction: layout,
                ..Default::default()
            };
            let saved = serde_json::to_value(&s).unwrap();
            assert_eq!(read(saved).layout_direction, layout);
        }
        let newer = read(serde_json::json!({ "language": "ar", "layout_direction": "top" }));
        assert_eq!(newer.layout_direction, Layout::Automatic);
        assert_eq!(newer.language.as_deref(), Some("ar"));
    }
}
