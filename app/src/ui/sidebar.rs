use rune::{El, Tx, el, text};
use rune_kit::shell::{Sidebar, SidebarRow};

use super::Ui;
use crate::state::{App, Screen};
use crate::{keys, theme};

const ROW_H: f32 = 30.0;

fn nav(ui: &Ui, label: &str, i: &'static rune::Icon, target: Screen, count: Option<usize>) -> El {
    let selected = match (&ui.s.screen, &target) {
        (Screen::Guide(_), Screen::Guides) | (Screen::Sop(_), Screen::Sops) => true,
        (a, b) => a == b,
    };
    let mut r = SidebarRow::new(label)
        .icon(i)
        .height(ROW_H)
        .selected(selected)
        .on_select(move |s: &mut App, _| s.go(target.clone()));
    if let Some(n) = count.filter(|n| *n > 0) {
        r = r.detail(n.to_string());
    }
    r.build(ui.k).key(format!("nav-{}", label.to_lowercase()))
}

fn recorder(ui: &Ui) -> El {
    let Some((_, paused)) = ui.s.recording() else {
        return SidebarRow::new("Record")
            .icon(&theme::RECORD)
            .height(ROW_H)
            .detail(keys::global(keys::RECORD))
            .on_select(|s: &mut App, tx: &mut Tx| s.start_recording(tx))
            .build(ui.k)
            .key("sidebar-record");
    };
    let tint = if paused {
        ui.k.c.warning.icon
    } else {
        theme::recording()
    };
    SidebarRow::new(if paused { "Paused" } else { "Recording" })
        .avatar(
            el().size(16.0, 16.0)
                .center()
                .child(el().size(8.0, 8.0).radius(4.0).fill(tint)),
        )
        .height(ROW_H)
        .trailing(
            text(crate::shell::clock(ui.s).unwrap_or_default())
                .font(ui.k.ty.ui)
                .color(ui.k.c.text_muted)
                .key("record-clock"),
        )
        .on_select(|s: &mut App, tx: &mut Tx| s.stop_recording(tx))
        .build(ui.k)
        .key("recording")
}

pub fn view(ui: &Ui) -> El {
    let lib = &ui.s.lib;
    let open_feedback = lib.feedback.iter().filter(|f| !f.resolved).count();
    Sidebar::new()
        .label("Navigation")
        .inset(0.0)
        .row_gap(2.0)
        .header(recorder(ui))
        .header(el().h(10.0))
        .header(nav(
            ui,
            "Guides",
            &theme::GUIDE,
            Screen::Guides,
            Some(lib.guides.len()),
        ))
        .header(nav(
            ui,
            "SOPs",
            &theme::SOP,
            Screen::Sops,
            Some(lib.sops.len()),
        ))
        .header(nav(
            ui,
            "Feedback",
            &theme::FEEDBACK,
            Screen::Feedback,
            Some(open_feedback),
        ))
        .footer(
            rune::col()
                .gap(2.0)
                .child(nav(
                    ui,
                    "Settings",
                    &theme::SETTINGS,
                    Screen::Settings,
                    None,
                ))
                .child(
                    SidebarRow::new("Quit OpenScribe")
                        .height(ROW_H)
                        .on_select(|_: &mut App, tx: &mut Tx| tx.quit())
                        .build(ui.k)
                        .key("nav-quit"),
                ),
        )
        .build(ui.k)
}
