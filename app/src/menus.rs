use openscribe_core::model::FeedbackKind;
use rune::{App as RuneApp, MenuItem, Tx};

use crate::shell;
use crate::state::{App, Modal, Screen};

fn item(title: &str, chord: &str, action: fn(&mut App, &mut Tx)) -> MenuItem<App> {
    let item = MenuItem::new(title, action).keys_first();
    match chord.parse() {
        Ok(shortcut) if !chord.is_empty() => item.key_equivalent(shortcut),
        _ => item,
    }
}

fn open(s: &mut App, screen: Screen) {
    shell::show_main();
    s.modal = None;
    s.go(screen);
}

pub fn install(app: RuneApp<App>) -> RuneApp<App> {
    let items = [
        item("Settings…", "cmd+comma", |s, _| open(s, Screen::Settings)).id("settings"),
        item("New Guide", "cmd+n", |s, _| {
            shell::show_main();
            s.modal = None;
            s.new_guide();
        })
        .menu("File"),
        item("Start or Stop Recording", "cmd+r", |s, tx| {
            s.modal = None;
            s.toggle_recording(tx);
        })
        .id("record")
        .menu("File"),
        MenuItem::separator().menu("File"),
        item("Report an Issue…", "cmd+shift+f", |s, _| {
            shell::show_main();
            s.open_report(FeedbackKind::Bug);
        })
        .menu("File"),
        item("Guides", "cmd+1", |s, _| open(s, Screen::Guides)).menu("View"),
        item("SOPs", "cmd+2", |s, _| open(s, Screen::Sops)).menu("View"),
        item("Feedback", "cmd+3", |s, _| open(s, Screen::Feedback)).menu("View"),
        MenuItem::separator().menu("View"),
        item("Search Guides", "cmd+f", |s, _| {
            open(s, Screen::Guides);
            s.search.focused = true;
        })
        .menu("View"),
        item("Back", "cmd+bracketleft", |s, _| {
            s.modal = None;
            s.back();
        })
        .menu("View"),
        item("Keyboard Shortcuts", "cmd+slash", |s, _| {
            shell::show_main();
            s.modal = Some(Modal::Shortcuts);
        })
        .menu("Help"),
        item("Start or Stop Recording", "", |s, tx| {
            s.modal = None;
            s.toggle_recording(tx);
        })
        .id("dock-record")
        .dock(),
        item("New Guide", "", |s, _| {
            shell::show_main();
            s.modal = None;
            s.new_guide();
        })
        .id("dock-new")
        .dock(),
    ];
    items
        .into_iter()
        .fold(app.standard_menus(), RuneApp::menu_item)
}
