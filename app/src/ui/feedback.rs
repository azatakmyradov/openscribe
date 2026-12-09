//! The feedback inbox: every report filed in the app, kept locally, one click from a GitHub issue.

use openscribe_core::feedback as fb;
use openscribe_core::model::{Feedback, FeedbackKind, ago};
use rune::{El, Tx, col, row, text};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, ControlSize};

use super::Ui;
use super::common::{self, ghost_icon, page};
use crate::state::App;
use crate::theme;

fn kind_badge(ui: &Ui, kind: FeedbackKind) -> El {
    let v = match kind {
        FeedbackKind::Bug => BadgeVariant::Danger,
        FeedbackKind::Idea => BadgeVariant::Accent,
        FeedbackKind::Question => BadgeVariant::Subtle,
    };
    Badge::new(kind.label()).variant(v).build(ui.k)
}

fn item(ui: &Ui, f: &Feedback) -> El {
    let (open, copy, toggle, del) = (f.id.clone(), f.id.clone(), f.id.clone(), f.id.clone());
    let resolved = f.resolved;
    let send = Button::new("Send to GitHub")
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .icon(&theme::LINK)
        .help("Opens a prefilled issue in your browser")
        .on_press(move |s: &mut App, tx: &mut Tx| match s.issue_url(&open) {
            Some(url) => {
                if let Err(e) = tx.open_url(&url) {
                    s.fail("Couldn't open your browser", format!("{e:?}"));
                }
            }
            None => s.fail("Set the issue repository first", "Settings → Feedback takes an owner/name repository."),
        })
        .build(ui.k)
        .key(format!("send-{}", f.id));
    let actions = row()
        .gap(4.0)
        .center_y()
        .child(send)
        .child(
            Button::new("Copy")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .icon(&rune_kit::glyphs::COPY)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Some(f) = s.lib.feedback.iter().find(|f| f.id == copy) {
                        tx.copy(format!("## {}\n\n{}", f.title, fb::markdown(f)));
                        s.notify("Report copied as Markdown", None);
                    }
                })
                .build(ui.k)
                .key(format!("copy-{}", f.id)),
        )
        .child(common::ghost(ui, if resolved { "Reopen" } else { "Mark resolved" }, Some(&rune_kit::glyphs::CHECK), move |s: &mut App| s.set_resolved(&toggle, !resolved)).key(format!("resolve-{}", f.id)))
        .child(ghost_icon(ui, &theme::TRASH, "Delete report", move |s: &mut App| s.delete_feedback(&del)).key(format!("delete-{}", f.id)));
    let mut c = col()
        .key(format!("feedback-{}", f.id))
        .w_full()
        .gap(10.0)
        .padding(18.0)
        .radius(ui.k.radius.lg)
        .fill(ui.card_fill())
        .border(1.0, ui.line())
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(kind_badge(ui, f.kind))
                .child(text(f.title.clone()).font(ui.k.ty.body_medium).color(if resolved { ui.k.c.text_muted } else { ui.k.c.text_strong }).grow(1.0).shrink().truncate())
                .child(if resolved { Badge::new("Resolved").variant(BadgeVariant::Success).build(ui.k) } else { rune::el() }),
        );
    if !f.body.is_empty() {
        c = c.child(text(f.body.clone()).font(ui.k.ty.body).color(ui.k.c.text_muted).wrap().max_lines(4));
    }
    let meta = format!("From {} · {}{}", f.context, ago(f.created, ui.s.wall), if f.diagnostics.is_some() { " · diagnostics attached" } else { "" });
    c.child(row().w_full().center_y().justify_between().gap(12.0).flex_wrap().child(text(meta).font(ui.k.ty.small).color(ui.k.c.text_faint)).child(actions))
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> El {
    let s = ui.s;
    let actions = row()
        .gap(8.0)
        .child(common::secondary(ui, "Share an idea", Some(&theme::SPARK), |s: &mut App| s.open_report(FeedbackKind::Idea)))
        .child(common::primary(ui, "Report an issue", Some(&theme::BUG), |s: &mut App| s.open_report(FeedbackKind::Bug)));
    let body = if s.lib.feedback.is_empty() {
        common::empty(
            ui,
            &theme::FEEDBACK,
            "No reports yet",
            &format!("Spotted a bug or have an idea? Report it from anywhere with the button in the toolbar or {}. Reports stay here until you send them.", crate::REPORT_SHORTCUT),
            Some(common::primary(ui, "Report an issue", Some(&theme::BUG), |s: &mut App| s.open_report(FeedbackKind::Bug))),
        )
    } else {
        let mut list: Vec<&Feedback> = s.lib.feedback.iter().collect();
        list.sort_by_key(|f| (f.resolved, -f.created));
        let open = list.iter().filter(|f| !f.resolved).count();
        let summary = format!("{} open · {} resolved · sending to github.com/{}", open, list.len() - open, s.repo.text.trim());
        list.iter().fold(col().w_full().gap(12.0).child(text(summary).font(ui.k.ty.small).color(ui.k.c.text_muted)), |c, f| c.child(item(ui, f)))
    };
    page(ui, "feedback", common::title(ui, "Feedback"), Some(common::subtitle(ui, "Bugs and ideas you've reported. Send any of them to GitHub as an issue.")), Some(actions), body)
}
