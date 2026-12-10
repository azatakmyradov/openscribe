use openscribe_core::feedback as fb;
use openscribe_core::model::{Feedback, FeedbackKind, ago};
use rune::{El, Tx, el, row};
use rune_kit::{ControlSize, IconButton, IconButtonVariant};

use super::Ui;
use super::common::{self, ghost_icon, pane};
use crate::state::App;
use crate::theme;

fn kind_dot(ui: &Ui, kind: FeedbackKind) -> El {
    let c = match kind {
        FeedbackKind::Bug => ui.k.c.danger.icon,
        FeedbackKind::Idea => ui.accent(),
        FeedbackKind::Question => ui.k.c.icon_faint,
    };
    el().size(16.0, 16.0)
        .center()
        .child(el().size(8.0, 8.0).radius(4.0).fill(c))
}

fn item(ui: &Ui, f: &Feedback) -> El {
    let (open, copy, toggle, del) = (f.id.clone(), f.id.clone(), f.id.clone(), f.id.clone());
    let resolved = f.resolved;
    let send = IconButton::new(&theme::LINK)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label("Send to GitHub")
        .help("Send to GitHub")
        .on_press(move |s: &mut App, tx: &mut Tx| match s.issue_url(&open) {
            Some(url) => {
                if let Err(e) = tx.open_url(&url) {
                    s.fail("Couldn't open your browser", format!("{e:?}"));
                }
            }
            None => s.fail("Set the issue repository first", "Settings → Feedback"),
        })
        .build(ui.k)
        .key(format!("send-{}", f.id));
    let copy = IconButton::new(&rune_kit::glyphs::COPY)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label("Copy as Markdown")
        .help("Copy as Markdown")
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(f) = s.lib.feedback.iter().find(|f| f.id == copy) {
                tx.copy(format!("## {}\n\n{}", f.title, fb::markdown(f)));
                s.notify("Copied as Markdown", None);
            }
        })
        .build(ui.k)
        .key(format!("copy-{}", f.id));
    let actions = row()
        .group_opacity(0.0, 1.0)
        .gap(2.0)
        .center_y()
        .child(send)
        .child(copy)
        .child(
            ghost_icon(
                ui,
                &rune_kit::glyphs::CHECK,
                if resolved { "Reopen" } else { "Mark resolved" },
                move |s: &mut App| s.set_resolved(&toggle, !resolved),
            )
            .key(format!("resolve-{}", f.id)),
        )
        .child(
            ghost_icon(ui, &theme::TRASH, "Delete", move |s: &mut App| {
                s.delete_feedback(&del)
            })
            .key(format!("delete-{}", f.id)),
        );
    let meta = format!(
        "{} · {} · {}",
        f.kind.label(),
        f.screen,
        ago(f.created, ui.s.wall)
    );
    let meta = if f.body.is_empty() {
        meta
    } else {
        format!("{}\n{meta}", f.body)
    };
    common::item(
        ui,
        &format!("feedback-{}", f.id),
        Some(kind_dot(ui, f.kind)),
        &f.title,
        Some(meta),
        Some(actions),
    )
    .hover_group()
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> common::Page {
    let s = ui.s;
    let report = common::secondary(ui, "Report an issue", Some(&theme::BUG), |s: &mut App| {
        s.open_report(FeedbackKind::Bug)
    })
    .key("feedback-report");
    if s.lib.feedback.is_empty() {
        let body = common::empty(
            ui,
            &theme::FEEDBACK,
            "No reports yet",
            &format!(
                "Report a bug or idea from anywhere with {}",
                crate::REPORT_SHORTCUT
            ),
            None,
        );
        return pane(ui, "feedback", "Feedback", false, vec![report], body);
    }
    let mut list: Vec<&Feedback> = s.lib.feedback.iter().collect();
    list.sort_by_key(|f| -f.created);
    let open: Vec<El> = list
        .iter()
        .filter(|f| !f.resolved)
        .map(|f| item(ui, f))
        .collect();
    let done: Vec<El> = list
        .iter()
        .filter(|f| f.resolved)
        .map(|f| item(ui, f))
        .collect();
    let mut body = common::stack();
    if !open.is_empty() {
        body = body.child(common::section(ui, "open", "Open", open));
    }
    if !done.is_empty() {
        body = body.child(common::section(ui, "resolved", "Resolved", done));
    }
    pane(ui, "feedback", "Feedback", false, vec![report], body)
}
