use openscribe_native::Permission;
use rune::{El, Tx, row};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, SegmentedControl, TextInput,
};

use super::Ui;
use super::common::{self, pane, section, setting, toggle};
use super::modals::keycaps;
use crate::keys;
use crate::state::{App, Modal, Server, ThemePref};

fn show_button(ui: &Ui, key: &str, path: &std::path::Path) -> El {
    let p = path.to_path_buf();
    Button::new("Show")
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            let _ = std::fs::create_dir_all(&p);
            if let Err(e) = tx.open_path(&p) {
                s.fail("Couldn't open the folder", e.to_string());
            }
        })
        .build(ui.k)
        .key(key.to_string())
}

fn folder(path: &std::path::Path) -> String {
    let p = path.display().to_string();
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .and_then(|home| p.strip_prefix(&home).map(|rest| format!("~{rest}")))
        .unwrap_or(p)
}

fn permission(ui: &Ui, p: Permission, granted: bool) -> El {
    let (title, why) = match p {
        Permission::Accessibility => (
            "Accessibility",
            "Reads what you click, so steps say “Click Save”",
        ),
        Permission::ScreenRecording => ("Screen Recording", "Takes a screenshot for each step"),
    };
    let control = if granted {
        common::status(ui, ui.k.c.success.icon, "Allowed")
    } else {
        common::secondary(ui, "Allow…", None, move |s: &mut App| s.allow(p))
            .key(format!("allow-{p:?}"))
    };
    setting(ui, &format!("perm-{p:?}"), title, Some(why), control)
}

fn hotkey(ui: &Ui, key: &str, what: &str, chord: &str) -> El {
    let label = keys::global(chord);
    let caps: Vec<&str> = if cfg!(target_os = "macos") {
        label.split("").filter(|c| !c.is_empty()).collect()
    } else {
        label.split('+').collect()
    };
    setting(ui, key, what, None, keycaps(ui, &caps))
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> common::Page {
    let s = ui.s;
    let mut body = common::stack();

    let mut recording = Vec::new();
    if !s.desktop_supported {
        recording.push(setting(
            ui,
            "unsupported",
            "Desktop recording",
            Some("Works on macOS and Windows"),
            rune::el(),
        ));
    } else {
        if s.permissions_needed {
            recording.push(permission(
                ui,
                Permission::Accessibility,
                s.permissions.accessibility,
            ));
            recording.push(permission(
                ui,
                Permission::ScreenRecording,
                s.permissions.screen_recording,
            ));
        }
        let (hud, about) = if cfg!(target_os = "macos") {
            (
                "Recording island",
                "Clock by the notch; point at it to pause or finish",
            )
        } else {
            (
                "Recording bar",
                "Timer, last step, pause and finish while you record",
            )
        };
        recording.push(toggle(
            ui,
            "toggle-hud",
            hud,
            about,
            s.show_hud,
            |s: &mut App| s.set_show_hud(!s.show_hud),
        ));
    }
    let tray = if cfg!(target_os = "macos") {
        "Stays in the menu bar so shortcuts keep working"
    } else {
        "Stays in the notification area so shortcuts keep working"
    };
    recording.push(toggle(
        ui,
        "toggle-tray",
        "Keep running when closed",
        tray,
        s.close_to_tray,
        |s: &mut App| s.set_close_to_tray(!s.close_to_tray),
    ));
    body = body.child(section(ui, "settings-recording", "Recording", recording));

    if s.desktop_supported {
        body = body.child(section(
            ui,
            "settings-shortcuts",
            "Shortcuts",
            vec![
                hotkey(
                    ui,
                    "key-record",
                    "Start or finish a recording",
                    keys::RECORD,
                ),
                hotkey(ui, "key-pause", "Pause or resume", keys::PAUSE),
                hotkey(ui, "key-show", "Show OpenScribe", keys::SHOW),
                common::link_row(
                    ui,
                    "all-shortcuts",
                    "All shortcuts",
                    None,
                    |s: &mut App, _| s.modal = Some(Modal::Shortcuts),
                ),
            ],
        ));
    }

    let (dot, status) = match &s.server {
        Server::Listening(p) => (ui.k.c.success.icon, format!("On · port {p}")),
        Server::Starting => (ui.k.c.warning.icon, "Starting…".into()),
        Server::Failed(_) => (ui.k.c.danger.icon, "Off".into()),
    };
    let about = match &s.server {
        Server::Failed(e) => e.clone(),
        _ => "Adds page text and exact outlines in Chrome, Edge and Brave".into(),
    };
    let port = row()
        .gap(6.0)
        .center_y()
        .child(
            TextInput::new(&s.port)
                .height(28.0)
                .width(Some(80.0))
                .on_edit(|s: &mut App| &mut s.port)
                .on_submit(|s: &mut App, _| s.save_port())
                .build(ui.k)
                .key("port"),
        )
        .child(common::ghost(ui, "Apply", None, |s: &mut App| s.save_port()).key("port-apply"));
    let token = if s.token_shown {
        s.token.clone()
    } else {
        "•".repeat(16)
    };
    let token_controls = row()
        .gap(2.0)
        .center_y()
        .child(
            IconButton::new(&rune_kit::glyphs::EYE)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .label(if s.token_shown {
                    "Hide token"
                } else {
                    "Show token"
                })
                .help(if s.token_shown { "Hide" } else { "Show" })
                .on_press(|s: &mut App| s.token_shown = !s.token_shown)
                .build(ui.k)
                .key("token-show"),
        )
        .child(
            IconButton::new(&rune_kit::glyphs::COPY)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .label("Copy token")
                .help("Copy")
                .on_press(|s: &mut App, tx: &mut Tx| {
                    tx.copy(s.token.clone());
                    s.notify("Token copied", Some("Paste it into the extension".into()));
                })
                .build(ui.k)
                .key("token-copy"),
        );
    body = body.child(section(
        ui,
        "settings-extension",
        "Browser extension",
        vec![
            common::item(
                ui,
                "ext-status",
                None,
                "Connection",
                Some(about),
                Some(common::status(ui, dot, status)),
            ),
            setting(ui, "ext-port", "Port", None, port),
            common::item(
                ui,
                "ext-token",
                None,
                "Pairing token",
                Some(token),
                Some(token_controls),
            ),
            common::link_row(
                ui,
                "ext-install",
                "Install the extension",
                None,
                |s: &mut App, _| s.modal = Some(Modal::Connect),
            ),
        ],
    ));

    let picked = match s.theme {
        ThemePref::System => 0,
        ThemePref::Light => 1,
        ThemePref::Dark => 2,
    };
    let appearance = SegmentedControl::new(&["System", "Light", "Dark"], Some(picked))
        .on_pick(|s: &mut App, i, _| {
            s.set_theme(match i {
                1 => ThemePref::Light,
                2 => ThemePref::Dark,
                _ => ThemePref::System,
            })
        })
        .build(ui.k)
        .key("theme");
    body = body.child(section(
        ui,
        "settings-appearance",
        "Appearance",
        vec![setting(ui, "theme-row", "Theme", None, appearance)],
    ));

    let repo = TextInput::new(&s.repo)
        .height(28.0)
        .width(Some(200.0))
        .placeholder("owner/name")
        .on_edit(|s: &mut App| &mut s.repo)
        .on_submit(|s: &mut App, _| s.save_repo())
        .build(ui.k)
        .key("repo");
    let repo = row()
        .gap(6.0)
        .center_y()
        .child(repo)
        .child(common::ghost(ui, "Save", None, |s: &mut App| s.save_repo()).key("repo-save"));
    body = body.child(section(
        ui,
        "settings-feedback",
        "Feedback",
        vec![setting(
            ui,
            "repo-row",
            "GitHub repository",
            Some("Reports open as issues here"),
            repo,
        )],
    ));

    body = body.child(section(
        ui,
        "settings-files",
        "Files",
        vec![
            common::item(
                ui,
                "data-path",
                None,
                "Library",
                Some(folder(&s.data)),
                Some(show_button(ui, "data-show", &s.data)),
            ),
            common::item(
                ui,
                "exports-path",
                None,
                "Exports",
                Some(folder(&s.exports)),
                Some(show_button(ui, "exports-show", &s.exports)),
            ),
        ],
    ));
    pane(ui, "settings", "Settings", false, Vec::new(), body)
}
