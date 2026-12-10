use openscribe_core::model::{Sop, ago};
use openscribe_core::search;
use rune::{Cursor, El, col, row, text};
use rune_kit::TextInput;

use super::Ui;
use super::common::{self, pane};
use crate::state::{App, Screen};
use crate::theme;

fn sop_row(ui: &Ui, sop: &Sop) -> El {
    let id = sop.id.clone();
    let mut sub = Vec::new();
    if !sop.code.is_empty() {
        sub.push(sop.code.clone());
    }
    sub.push(format!("v{}", sop.version));
    if !sop.owner.is_empty() {
        sub.push(sop.owner.clone());
    }
    sub.push(common::plural(sop.guide_ids().count(), "guide", "guides"));
    row()
        .key(format!("sop-row-{}", sop.id))
        .w_full()
        .min_h(56.0)
        .px(common::ROW_PX)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .radius(ui.k.radius.md)
        .hover(ui.k.c.surface_hover)
        .cursor(Cursor::Pointer)
        .role("link")
        .label(sop.title.clone())
        .focusable(true)
        .on_press(move |s: &mut App| s.go(Screen::Sop(id.clone())))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(3.0)
                .child(
                    text(sop.title.clone())
                        .font(ui.k.ty.ui_medium)
                        .color(ui.k.c.text_base)
                        .truncate(),
                )
                .child(
                    text(sub.join(" · "))
                        .font(ui.description())
                        .color(ui.k.c.text_muted)
                        .truncate(),
                ),
        )
        .child(common::status_tag(ui, sop.status))
        .child(
            text(ago(sop.updated, ui.s.wall))
                .font(ui.description())
                .color(ui.k.c.text_faint)
                .w(64.0)
                .align(rune::Align::End),
        )
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> common::Page {
    let s = ui.s;
    let query = s.sop_search.text.trim();
    let hits = search::sops(&s.lib.sops, query);
    if s.lib.sops.is_empty() {
        let body = common::empty(
            ui,
            &theme::SOP,
            "No SOPs yet",
            "Bundle guides into a procedure with an owner and approvals",
            Some(
                common::primary(
                    ui,
                    "New SOP",
                    Some(&rune_kit::glyphs::PLUS),
                    |s: &mut App| s.open_new_sop(Vec::new()),
                )
                .key("sops-first"),
            ),
        );
        return pane(ui, "sops", "SOPs", false, Vec::new(), body);
    }
    let search_box = TextInput::new(&s.sop_search)
        .placeholder("Search")
        .leading_icon(&rune_kit::glyphs::SEARCH)
        .height(28.0)
        .width(Some(200.0))
        .on_edit(|s: &mut App| &mut s.sop_search)
        .build(ui.k)
        .key("sop-search");
    let new = common::secondary(
        ui,
        "New SOP",
        Some(&rune_kit::glyphs::PLUS),
        |s: &mut App| s.open_new_sop(Vec::new()),
    )
    .key("sops-new");
    let body = if hits.is_empty() {
        common::empty(
            ui,
            &rune_kit::glyphs::SEARCH,
            "Nothing matches",
            &format!("No SOP mentions “{query}”"),
            None,
        )
    } else {
        hits.iter()
            .fold(col().key("sop-list").w_full().gap(2.0), |c, sop| {
                c.child(sop_row(ui, sop))
            })
    };
    pane(ui, "sops", "SOPs", false, vec![search_box, new], body)
}
