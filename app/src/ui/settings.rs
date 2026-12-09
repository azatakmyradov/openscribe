use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, SegmentedControl, TextInput};

use super::Ui;
use super::common::{self, page};
use crate::state::{App, Modal, Server, ThemePref};
use crate::theme;

fn group(ui: &Ui, key: &str, title: &str, blurb: &str, body: El) -> El {
    col()
        .key(format!("settings-{key}"))
        .w_full()
        .gap(14.0)
        .padding(20.0)
        .radius(ui.k.radius.lg)
        .fill(ui.card_fill())
        .border(1.0, ui.line())
        .child(col().gap(4.0).child(text(title.to_string()).font(ui.h2()).color(ui.k.c.text_strong)).child(text(blurb.to_string()).font(ui.k.ty.body).color(ui.k.c.text_muted).wrap()))
        .child(body)
}

fn label(ui: &Ui, t: &str) -> El {
    text(t.to_string()).font(ui.k.ty.small_medium).color(ui.k.c.text_muted)
}

fn path_row(ui: &Ui, key: &str, title: &str, path: &std::path::Path) -> El {
    let p = path.to_path_buf();
    row()
        .key(key.to_string())
        .w_full()
        .gap(12.0)
        .center_y()
        .child(col().grow(1.0).shrink().gap(2.0).child(label(ui, title)).child(text(path.display().to_string()).font(ui.k.ty.mono).color(ui.k.c.text_base).truncate_middle()))
        .child(
            Button::new("Show")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    let _ = std::fs::create_dir_all(&p);
                    if let Err(e) = tx.open_path(&p) {
                        s.fail("Couldn't open the folder", e.to_string());
                    }
                })
                .build(ui.k),
        )
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> El {
    let s = ui.s;
    let (dot, status) = match &s.server {
        Server::Listening(p) => (ui.k.c.success.icon, format!("Listening on 127.0.0.1:{p}")),
        Server::Starting => (ui.k.c.warning.icon, "Starting…".into()),
        Server::Failed(e) => (ui.k.c.danger.icon, e.clone()),
    };
    let token = if s.token_shown { s.token.clone() } else { "•".repeat(24) };
    let capture = col()
        .w_full()
        .gap(14.0)
        .child(row().gap(8.0).center_y().child(rune::el().size(8.0, 8.0).radius(4.0).fill(dot)).child(text(status).font(ui.k.ty.ui).color(ui.k.c.text_base).wrap()))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_end()
                .child(
                    col().gap(6.0).child(label(ui, "Port")).child(
                        TextInput::new(&s.port)
                            .width(Some(120.0))
                            .on_edit(|s: &mut App| &mut s.port)
                            .on_submit(|s: &mut App, _| s.save_port())
                            .build(ui.k)
                            .key("port"),
                    ),
                )
                .child(common::secondary(ui, "Apply", None, |s: &mut App| s.save_port()).key("port-apply")),
        )
        .child(
            col().gap(6.0).child(label(ui, "Pairing token")).child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(text(token).font(ui.k.ty.mono).color(ui.k.c.text_base).grow(1.0).shrink().truncate().key("token"))
                    .child(common::ghost(ui, if s.token_shown { "Hide" } else { "Show" }, Some(&rune_kit::glyphs::EYE), |s: &mut App| s.token_shown = !s.token_shown).key("token-show"))
                    .child(
                        Button::new("Copy")
                            .variant(ButtonVariant::Outline)
                            .control_size(ControlSize::Small)
                            .icon(&rune_kit::glyphs::COPY)
                            .on_press(|s: &mut App, tx: &mut Tx| {
                                tx.copy(s.token.clone());
                                s.notify("Token copied", Some("Paste it into the extension's popup.".into()));
                            })
                            .build(ui.k)
                            .key("token-copy"),
                    ),
            ),
        )
        .child(row().child(common::ghost(ui, "How to install the extension", Some(&theme::PLUG), |s: &mut App| s.modal = Some(Modal::Connect))));

    let shortcuts = format!("{} starts and stops recording, {} pauses it. They work from any app.", crate::desktop::shortcut("R"), crate::desktop::shortcut("P"));
    let mut desktop = col().w_full().gap(14.0);
    if !s.desktop_supported {
        desktop = desktop.child(text("Desktop capture works on macOS and Windows.").font(ui.k.ty.body).color(ui.k.c.text_muted).wrap());
    } else {
        if s.permissions_needed {
            desktop = desktop
                .child(super::modals::permission_row(ui, openscribe_native::Permission::Accessibility, s.permissions.accessibility))
                .child(super::modals::permission_row(ui, openscribe_native::Permission::ScreenRecording, s.permissions.screen_recording));
        }
        desktop = desktop.child(text(shortcuts).font(ui.k.ty.small).color(ui.k.c.text_muted).wrap()).child(
            row().child(
                Button::new("Record a workflow")
                    .variant(ButtonVariant::Outline)
                    .icon(&theme::RECORD)
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_recording(tx))
                    .build(ui.k)
                    .key("settings-record"),
            ),
        );
    }

    let picked = match s.theme {
        ThemePref::System => 0,
        ThemePref::Light => 1,
        ThemePref::Dark => 2,
    };
    let appearance = SegmentedControl::new(&["System", "Light", "Dark"], Some(picked))
        .on_pick(|s: &mut App, i, _| s.set_theme(match i {
            1 => ThemePref::Light,
            2 => ThemePref::Dark,
            _ => ThemePref::System,
        }))
        .build(ui.k)
        .key("theme");

    let repo = row()
        .w_full()
        .gap(10.0)
        .items_end()
        .child(
            col().grow(1.0).gap(6.0).child(label(ui, "GitHub repository")).child(
                TextInput::new(&s.repo)
                    .width(None)
                    .placeholder("owner/name")
                    .on_edit(|s: &mut App| &mut s.repo)
                    .on_submit(|s: &mut App, _| s.save_repo())
                    .build(ui.k)
                    .key("repo"),
            ),
        )
        .child(common::secondary(ui, "Save", None, |s: &mut App| s.save_repo()).key("repo-save"));

    let files = col().w_full().gap(12.0).child(path_row(ui, "data-path", "Library", &s.data)).child(path_row(ui, "exports-path", "Exports", &s.exports));

    let body = col()
        .w_full()
        .gap(16.0)
        .child(group(ui, "desktop", "Desktop capture", "Record clicks, typing and screenshots in any app on this computer. Clicks in OpenScribe itself are never recorded.", desktop))
        .child(group(ui, "capture", "Browser extension", "Optional. In Chrome, Edge or Brave the extension adds page text, links and exact outlines. While it records, OpenScribe leaves browser clicks to it. Nothing leaves your machine.", capture))
        .child(group(ui, "appearance", "Appearance", "Follow your system, or pick one.", appearance))
        .child(group(ui, "feedback", "Feedback", "Reports you file in the app open as issues in this repository when you send them.", repo))
        .child(group(ui, "files", "Files", "Your guides, SOPs and screenshots live in the library folder; exports are written next to your documents.", files));
    page(ui, "settings", common::title(ui, "Settings"), None, None, body)
}
