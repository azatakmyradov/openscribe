use openscribe_core::model::{SopStatus, ago, now};
use rune::{El, col, row, text};

use super::Ui;
use super::common::{self, eyebrow, ico, icon_tile, page, plural, section_head};
use crate::state::{App, Screen};
use crate::theme;

fn action(ui: &Ui, key: &str, i: &'static rune::Icon, tint: rune::Color, title: &str, body: &str, f: impl Fn(&mut App, &mut rune::Tx) + 'static) -> El {
    col()
        .key(format!("quick-{key}"))
        .grow(1.0)
        .gap(10.0)
        .padding(18.0)
        .radius(ui.k.radius.lg)
        .fill(ui.card_fill())
        .border(1.0, ui.line())
        .hover(ui.k.c.surface_hover)
        .cursor(rune::Cursor::Pointer)
        .role("button")
        .label(title.to_string())
        .focusable(true)
        .on_press(f)
        .child(icon_tile(ui, i, tint, 36.0))
        .child(text(title.to_string()).font(ui.k.ty.body_medium).color(ui.k.c.text_strong))
        .child(text(body.to_string()).font(ui.k.ty.small).color(ui.k.c.text_muted).wrap())
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> El {
    let lib = &ui.s.lib;
    let actions = row()
        .w_full()
        .gap(12.0)
        .child(action(ui, "record", &theme::RECORD, theme::recording(), "Record a workflow", "Do the task once in any app. Every click becomes a step with a screenshot.", |s: &mut App, tx: &mut rune::Tx| {
            s.start_recording(tx)
        }))
        .child(action(ui, "sop", &theme::SOP, ui.accent(), "Build an SOP", "Turn guides into a standard operating procedure with approvals.", |s: &mut App, _: &mut rune::Tx| {
            s.open_new_sop(Vec::new())
        }))
        .child(action(ui, "write", &theme::PEN, ui.k.c.success.icon, "Write a guide", "Start from a blank guide and add screenshots by dragging them in.", |s: &mut App, _: &mut rune::Tx| s.new_guide()));

    let mut body = col().w_full().gap(32.0).child(actions);

    let recent: Vec<_> = lib.guides.iter().take(6).collect();
    let recent_block = if recent.is_empty() {
        common::empty(
            ui,
            &theme::RECORD,
            "Your first guide is one recording away",
            "Press record and do the task once, in any app. Every click becomes a step with a screenshot.",
            Some(rune_kit::Button::new("Record a workflow").variant(rune_kit::ButtonVariant::Submit).icon(&theme::RECORD).on_press(|s: &mut App, tx: &mut rune::Tx| s.start_recording(tx)).build(ui.k).key("empty-record")),
        )
    } else {
        let grid = recent.iter().fold(row().w_full().flex_wrap().gap(16.0), |r, g| r.child(super::guides::card(ui, g)));
        col().gap(14.0).child(section_head(ui, "Recent guides", Some(common::ghost(ui, "View all", None, |s: &mut App| s.go(Screen::Guides))))).child(grid)
    };
    body = body.child(recent_block);

    let wall = now();
    let attention: Vec<_> = lib
        .sops
        .iter()
        .filter(|s| s.status == SopStatus::InReview || s.next_review().is_some_and(|t| t < wall))
        .collect();
    if !attention.is_empty() {
        let mut list = col().w_full().radius(ui.k.radius.lg).border(1.0, ui.line()).fill(ui.card_fill()).clip_rounded(ui.k.radius.lg);
        for (i, sop) in attention.iter().enumerate() {
            let id = sop.id.clone();
            let why = if sop.status == SopStatus::InReview { "Waiting for review".to_string() } else { "Review date has passed".to_string() };
            let mut r = row()
                .key(format!("attn-{}", sop.id))
                .w_full()
                .gap(12.0)
                .center_y()
                .px(16.0)
                .py(12.0)
                .hover(ui.k.c.surface_hover)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App| s.go(Screen::Sop(id.clone())))
                .child(ico(ui, &theme::SOP, 16.0, ui.k.c.icon_muted))
                .child(col().grow(1.0).shrink().gap(2.0).child(text(sop.title.clone()).font(ui.k.ty.ui_medium).color(ui.k.c.text_strong).truncate()).child(text(why).font(ui.k.ty.small).color(ui.k.c.text_muted)))
                .child(common::status_badge(ui, sop.status));
            if i > 0 {
                r = r.border_sides([1.0, 0.0, 0.0, 0.0], ui.line());
            }
            list = list.child(r);
        }
        body = body.child(col().gap(14.0).child(section_head(ui, "Needs your attention", None)).child(list));
    }

    let steps: usize = lib.guides.iter().map(|g| g.action_count()).sum();
    let stats = format!(
        "{} · {} · {} captured",
        plural(lib.guides.len(), "guide", "guides"),
        plural(lib.sops.len(), "SOP", "SOPs"),
        plural(steps, "step", "steps")
    );
    let last = lib.guides.first().map(|g| format!(" · last edit {}", ago(g.updated, wall))).unwrap_or_default();
    page(
        ui,
        "home",
        col().gap(8.0).child(eyebrow(ui, "Workspace")).child(common::title(ui, "Document any process in minutes")),
        Some(common::subtitle(ui, format!("{stats}{last}"))),
        None,
        body,
    )
}
