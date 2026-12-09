use openscribe_core::model::FeedbackKind;
use rune::{El, Tx, col, row, text};
use rune_kit::shell::{Sidebar, SidebarRow};
use rune_kit::{Button, ButtonVariant, ControlSize};

use super::Ui;
use crate::state::{App, Screen, Server};
use crate::{desktop, theme};

fn nav(ui: &Ui, label: &str, i: &'static rune::Icon, target: Screen, count: Option<usize>) -> El {
    let selected = match (&ui.s.screen, &target) {
        (Screen::Guide(_), Screen::Guides) | (Screen::Sop(_), Screen::Sops) => true,
        (a, b) => a == b,
    };
    let mut r = SidebarRow::new(label).icon(i).height(34.0).selected(selected).on_select(move |s: &mut App, _| s.go(target.clone()));
    if let Some(n) = count.filter(|n| *n > 0) {
        r = r.detail(n.to_string());
    }
    r.build(ui.k).key(format!("nav-{}", label.to_lowercase()))
}

fn brand(ui: &Ui) -> El {
    let mark = row().size(26.0, 26.0).radius(8.0).center().fill(ui.accent()).child(text("O").font(ui.k.ty.ui_medium).color(rune::Color::WHITE));
    row().gap(10.0).center_y().px(6.0).py(4.0).child(mark).child(text("OpenScribe").font(ui.h2()).color(ui.k.c.text_strong))
}

fn recorder(ui: &Ui) -> El {
    let Some((guide, paused)) = ui.s.recording() else {
        return Button::new("Record a workflow")
            .variant(ButtonVariant::Outline)
            .icon(&theme::RECORD)
            .help(format!("Record clicks in any app ({})", desktop::shortcut("R")))
            .on_press(|s: &mut App, tx: &mut Tx| s.start_recording(tx))
            .build(ui.k)
            .key("sidebar-record")
            .w_full();
    };
    let steps = ui.s.lib.guide(guide).map_or(0, |g| g.action_count());
    let (dot, title) = if paused { (ui.k.c.warning.icon, "Paused") } else { (theme::recording(), "Recording") };
    let toggle = Button::new(if paused { "Resume" } else { "Pause" })
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .icon(if paused { &theme::PLAY } else { &theme::PAUSE })
        .help(format!("Pause or resume ({})", desktop::shortcut("P")))
        .on_press(|s: &mut App| s.toggle_pause())
        .build(ui.k)
        .key("record-pause")
        .grow(1.0);
    let stop = Button::new("Stop")
        .variant(ButtonVariant::Danger)
        .control_size(ControlSize::Small)
        .icon(&theme::STOP)
        .help(format!("Stop and open the guide ({})", desktop::shortcut("R")))
        .on_press(|s: &mut App, tx: &mut Tx| s.stop_recording(tx))
        .build(ui.k)
        .key("record-stop")
        .grow(1.0);
    col()
        .key("recording")
        .w_full()
        .gap(10.0)
        .padding(12.0)
        .radius(ui.k.radius.md)
        .fill(ui.k.c.layer_01)
        .border(1.0, ui.line())
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(rune::el().size(8.0, 8.0).radius(4.0).fill(dot))
                .child(text(title).font(ui.k.ty.ui_medium).color(ui.k.c.text_strong).grow(1.0))
                .child(text(format!("{steps} step{}", if steps == 1 { "" } else { "s" })).font(ui.k.ty.small).color(ui.k.c.text_muted)),
        )
        .child(row().w_full().gap(8.0).child(toggle).child(stop))
}

fn capture_status(ui: &Ui) -> El {
    let (dot, label) = match (&ui.s.server, ui.s.lib.guides.iter().any(|g| g.recording)) {
        (_, true) => (theme::recording(), "Recording…".to_string()),
        (Server::Listening(p), _) => (ui.k.c.success.icon, format!("Ready to capture · :{p}")),
        (Server::Starting, _) => (ui.k.c.warning.icon, "Starting capture…".to_string()),
        (Server::Failed(_), _) => (ui.k.c.danger.icon, "Capture is off".to_string()),
    };
    row()
        .key("capture-status")
        .w_full()
        .gap(8.0)
        .center_y()
        .px(10.0)
        .py(8.0)
        .radius(ui.k.radius.md)
        .fill(ui.k.c.layer_01)
        .border(1.0, ui.line())
        .hover(ui.k.c.surface_hover)
        .on_press(|s: &mut App| s.go(Screen::Settings))
        .child(rune::el().size(8.0, 8.0).radius(4.0).fill(dot))
        .child(text(label).font(ui.k.ty.small).color(ui.k.c.text_muted).truncate())
}

pub fn view(ui: &Ui) -> El {
    let lib = &ui.s.lib;
    let open_feedback = lib.feedback.iter().filter(|f| !f.resolved).count();
    let new = Button::new("New guide")
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Regular)
        .icon(&rune_kit::glyphs::PLUS)
        .on_press(|s: &mut App| s.new_guide())
        .build(ui.k)
        .key("sidebar-new")
        .w_full();
    let header = col().gap(14.0).pb(8.0).child(brand(ui)).child(col().w_full().gap(8.0).child(new).child(recorder(ui)));
    Sidebar::new()
        .label("Navigation")
        .inset(0.0)
        .row_gap(2.0)
        .header(header)
        .header(nav(ui, "Home", &theme::HOME, Screen::Home, None))
        .header(nav(ui, "Guides", &theme::GUIDE, Screen::Guides, Some(lib.guides.len())))
        .header(nav(ui, "SOPs", &theme::SOP, Screen::Sops, Some(lib.sops.len())))
        .header(nav(ui, "Feedback", &theme::FEEDBACK, Screen::Feedback, Some(open_feedback)))
        .footer(
            col()
                .gap(6.0)
                .child(capture_status(ui))
                .child(
                    SidebarRow::new("Report an issue")
                        .icon(&theme::BUG)
                        .height(32.0)
                        .on_select(|s: &mut App, _| s.open_report(FeedbackKind::Bug))
                        .build(ui.k)
                        .key("nav-report"),
                )
                .child(nav(ui, "Settings", &theme::SETTINGS, Screen::Settings, None)),
        )
        .build(ui.k)
}
