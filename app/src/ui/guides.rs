use openscribe_core::model::{Guide, ago};
use openscribe_core::search;
use rune::{El, Tx, col, el, row, text};
use rune_kit::TextInput;

use super::Ui;
use super::common::{self, pane, plural};
use crate::state::{App, Screen};
use crate::{keys, theme};

pub fn guide_row(ui: &Ui, g: &Guide) -> El {
    let id = g.id.clone();
    let mut meta = row().gap(6.0).center_y();
    if g.recording {
        meta = meta
            .child(el().size(6.0, 6.0).radius(3.0).fill(theme::recording()))
            .child(
                text("Recording")
                    .font(ui.description())
                    .color(theme::recording()),
            );
    } else {
        meta = meta.child(
            text(plural(g.action_count(), "step", "steps"))
                .font(ui.description())
                .color(ui.k.c.text_muted),
        );
    }
    row()
        .key(format!("guide-row-{}", g.id))
        .w_full()
        .min_h(64.0)
        .px(10.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .radius(ui.k.radius.md)
        .hover(ui.k.c.surface_hover)
        .cursor(rune::Cursor::Pointer)
        .role("link")
        .label(g.title.clone())
        .focusable(true)
        .on_press(move |s: &mut App| s.go(Screen::Guide(id.clone())))
        .child(common::thumb(ui, g.cover(), 72.0, 46.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(3.0)
                .child(
                    text(g.title.clone())
                        .font(ui.k.ty.ui_medium)
                        .color(ui.k.c.text_base)
                        .truncate(),
                )
                .child(meta),
        )
        .child(
            text(ago(g.updated, ui.s.wall))
                .font(ui.description())
                .color(ui.k.c.text_faint),
        )
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> common::Page {
    let s = ui.s;
    let query = s.search.text.trim();
    let hits = search::guides(&s.lib.guides, query);
    let new = common::secondary(
        ui,
        "New guide",
        Some(&rune_kit::glyphs::PLUS),
        |s: &mut App| s.new_guide(),
    )
    .key("guides-new");
    if s.lib.guides.is_empty() {
        let record = rune_kit::Button::new("Record a workflow")
            .variant(rune_kit::ButtonVariant::Submit)
            .icon(&theme::RECORD)
            .on_press(|s: &mut App, tx: &mut Tx| s.start_recording(tx))
            .build(ui.k)
            .key("empty-record");
        let body = common::empty(
            ui,
            &theme::GUIDE,
            "No guides yet",
            &format!(
                "Record a task once. Every click becomes a step. {}",
                keys::global(keys::RECORD)
            ),
            Some(record),
        );
        return pane(ui, "guides", "Guides", false, vec![new], body);
    }
    let search_box = TextInput::new(&s.search)
        .placeholder("Search")
        .leading_icon(&rune_kit::glyphs::SEARCH)
        .height(28.0)
        .width(Some(200.0))
        .on_edit(|s: &mut App| &mut s.search)
        .build(ui.k)
        .key("guide-search");
    let body = if hits.is_empty() {
        common::empty(
            ui,
            &rune_kit::glyphs::SEARCH,
            "Nothing matches",
            &format!("No guide or step mentions “{query}”"),
            None,
        )
    } else {
        hits.iter()
            .fold(col().key("guide-list").w_full().gap(2.0), |c, g| {
                c.child(guide_row(ui, g))
            })
    };
    pane(ui, "guides", "Guides", false, vec![search_box, new], body)
}
