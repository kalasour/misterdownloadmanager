//! View → Toolbar in the main window (#2741): its menu, the buttons the toolbar shows and the
//! menu of those a narrow window has no room for. What the user chose, and the window that
//! chooses it, are toolbar.rs's; chrome.rs draws the band.

use super::*;
use crate::toolbar::{Customize, Layout, PREVIEW, Text};

/// A button as `chrome::toolbar` takes it: its icon, English label, whether it can be used, and
/// for a toggle whether it is on.
type BarButton = (Icon, &'static str, bool, Option<bool>);

impl App {
    /// The buttons the toolbar shows, in the user's order, each with what it does.
    pub(super) fn shown_toolbar_buttons(&self) -> Vec<(BarButton, Cmd)> {
        let all = self.toolbar_buttons();
        // The preview pane's toggle (#1368), its picture on the pane's side.
        // i18n: toolbar toggle button: shows or hides the preview pane (the selected download's picture and details)
        let mut preview = (Icon::PreviewPane, "Preview", self.settings.preview_pane);
        if winui::rtl() {
            preview.0 = Icon::PreviewPaneLeft;
        }
        self.settings
            .toolbar
            .shown_buttons()
            .into_iter()
            .map(|b| {
                if b == PREVIEW {
                    let (icon, label, on) = preview;
                    ((icon, label, true, Some(on)), Cmd::TogglePreview)
                } else {
                    let (icon, label, enabled, cmd) = all[b];
                    ((icon, label, enabled, None), cmd)
                }
            })
            .collect()
    }

    /// View → Toolbar's items, and the toolbar's right-click menu.
    pub(super) fn toolbar_menu(&self) -> Vec<MenuEntry<Cmd>> {
        use MenuEntry::{Item as I, Radio, Sep};
        let bar = &self.settings.toolbar;
        let shows = bar.look().is_some();
        let text = |t| bar.text == t;
        vec![
            I(
                // i18n: View → Toolbar: a check item: the toolbar shows in the main window
                "&Show toolbar",
                Cmd::ToggleToolbar,
                true,
                shows,
            ),
            Sep,
            Radio(
                // i18n: View → Toolbar: the size of the toolbar's icons
                "&Large icons",
                Cmd::ToolbarSmall(false),
                shows,
                !bar.small,
            ),
            Radio(
                // i18n: View → Toolbar: the size of the toolbar's icons
                "S&mall icons",
                Cmd::ToolbarSmall(true),
                shows,
                bar.small,
            ),
            Sep,
            Radio(
                // i18n: View → Toolbar: each button's text is under its icon
                "Text &under the icons",
                Cmd::ToolbarText(Text::Under),
                shows,
                text(Text::Under),
            ),
            Radio(
                // i18n: View → Toolbar: each button's text is beside its icon
                "Text &beside the icons",
                Cmd::ToolbarText(Text::Beside),
                shows,
                text(Text::Beside),
            ),
            Radio(
                // i18n: View → Toolbar: the buttons show their icon alone
                "&No text",
                Cmd::ToolbarText(Text::None),
                shows,
                text(Text::None),
            ),
            Sep,
            // i18n: View → Toolbar: opens the window that chooses the toolbar's buttons and their order
            I("&Customize...", Cmd::CustomizeToolbar, true, false),
        ]
    }

    /// The menu of the toolbar's "»": its buttons from `first` on, by their names; one with a
    /// menu of its own opens it.
    pub(super) fn toolbar_more(&self, first: usize) -> Vec<MenuEntry<Cmd>> {
        self.shown_toolbar_buttons()
            .into_iter()
            .skip(first)
            .map(|((icon, label, enabled, on), cmd)| {
                let name = crate::i18n::tc("toolbar", label).replace('&', "&&");
                let name = chrome::label(&name);
                match icon {
                    Icon::AddTorrent => {
                        MenuEntry::Sub(name, true, self.popup_entries(Popup::TorrentDrop).0)
                    }
                    Icon::StartQueue => MenuEntry::Sub(name, true, self.queue_drop(true)),
                    Icon::StopQueue => MenuEntry::Sub(name, true, self.queue_drop(false)),
                    _ => MenuEntry::Item(name, cmd, enabled, on == Some(true)),
                }
            })
            .collect()
    }

    /// View → Toolbar's commands.
    pub(super) fn run_toolbar(&mut self, cmd: Cmd, ctx: &egui::Context) {
        let mut layout = self.settings.toolbar.clone();
        match cmd {
            Cmd::ToggleToolbar => layout.toggle(),
            Cmd::ToolbarSmall(small) => layout.small = small,
            Cmd::ToolbarText(text) => layout.text = text,
            Cmd::CustomizeToolbar => {
                if self.toolbar_dialog.is_some() {
                    // Open already: brought forward with what was changed in it.
                    crate::toolbar::raise(ctx);
                } else {
                    self.toolbar_dialog = Some(Customize::new(&layout));
                }
                return;
            }
            _ => return,
        }
        self.set_toolbar(layout);
        ctx.request_repaint();
    }

    /// The toolbar from now on, saved.
    pub(super) fn set_toolbar(&mut self, layout: Layout) {
        self.settings.toolbar = layout;
        // Gone with the keys: they go back to the list.
        if self.toolbar_keys && self.settings.toolbar.look().is_none() {
            self.give_keys(Pane::List);
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::super::start_disk_tests::app_with;
    use super::*;
    use crate::toolbar::STANDARD;

    fn labels(app: &App) -> Vec<&'static str> {
        app.shown_toolbar_buttons()
            .iter()
            .map(|(b, _)| b.1)
            .collect()
    }

    fn view_toolbar(app: &App) -> (bool, usize) {
        app.menu_entries(3)
            .into_iter()
            .find_map(|e| match e {
                MenuEntry::Sub("Toolbar", on, items) => Some((on, items.len())),
                _ => None,
            })
            .expect("View has Toolbar")
    }

    /// The table the settings and the window go by is the toolbar's own: same buttons, same
    /// order, same words.
    #[test]
    fn the_table_of_buttons_is_the_toolbars() {
        let app = app_with(Vec::new());
        let mut own: Vec<(Icon, &str)> = app
            .toolbar_buttons()
            .iter()
            .map(|(i, l, ..)| (*i, *l))
            .collect();
        own.push((Icon::PreviewPane, "Preview"));
        let table: Vec<(Icon, &str)> = STANDARD.iter().map(|(_, i, l)| (*i, *l)).collect();
        assert!(
            own == table,
            "a button is missing from toolbar.rs's STANDARD, or out of order"
        );
        assert_eq!(labels(&app), Vec::from_iter(STANDARD.iter().map(|s| s.2)));
    }

    /// Each button does its own thing wherever it was moved.
    #[test]
    fn a_moved_button_keeps_its_command() {
        let mut app = app_with(Vec::new());
        let mut layout = Layout::default();
        // Preview first, then Resume and Add URL; the others off.
        layout.set_buttons(&[PREVIEW, 2, 0]);
        app.set_toolbar(layout);
        let cmds: Vec<Cmd> = app.shown_toolbar_buttons().iter().map(|b| b.1).collect();
        assert_eq!(cmds, [Cmd::TogglePreview, Cmd::Resume, Cmd::AddUrl]);
        assert!(app.dirty, "saved");
    }

    /// Hidden, the toolbar leaves its place to the panes, and View → Toolbar still brings it
    /// back; the same with every button taken off.
    #[test]
    fn the_way_back_stays_in_the_menu() {
        let ctx = egui::Context::default();
        let mut app = app_with(Vec::new());
        assert_eq!(chrome::pane_top(app.settings.toolbar.look()), 70.0);
        app.toolbar_keys = true;
        app.run(Cmd::ToggleToolbar, None, &ctx);
        assert_eq!(app.settings.toolbar.look(), None);
        assert!(!app.toolbar_keys, "its keys went to the list");
        assert!(chrome::pane_top(None) < 10.0);
        assert_eq!(view_toolbar(&app), (true, 10));
        app.run(Cmd::ToggleToolbar, None, &ctx);
        assert!(app.settings.toolbar.look().is_some());

        let mut none = Layout::default();
        none.set_buttons(&[]);
        app.set_toolbar(none);
        assert_eq!(app.settings.toolbar.look(), None);
        assert!(view_toolbar(&app).0);
        app.run(Cmd::ToggleToolbar, None, &ctx);
        assert_eq!(labels(&app).len(), STANDARD.len(), "the standard ones");
    }

    /// The "»" menu holds every button that doesn't fit, with their own menus.
    #[test]
    fn the_more_menu_holds_the_rest() {
        let app = app_with(Vec::new());
        let rest = app.toolbar_more(9);
        assert_eq!(rest.len(), STANDARD.len() - 9);
        // By variables: the catalog's extractor takes literal ones as texts to translate.
        let (scheduler, start, preview) = ("Scheduler", "Start Queue", "Preview");
        assert!(matches!(
            &rest[0],
            MenuEntry::Item(l, Cmd::Scheduler, true, false) if *l == scheduler
        ));
        assert!(matches!(
            &rest[1],
            MenuEntry::Sub(l, true, queues) if *l == start && !queues.is_empty()
        ));
        assert!(matches!(
            &rest[3],
            MenuEntry::Item(l, Cmd::TogglePreview, true, false) if *l == preview
        ));
    }
}
