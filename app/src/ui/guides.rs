use openscribe_core::model::{Guide, ago};
use openscribe_core::search;
use rune::{El, col, row, text};
use rune_kit::{Badge, BadgeVariant, TextInput};

use super::Ui;
use super::common::{self, page, plural};
use crate::state::{App, Screen};
use crate::theme;

pub const CARD_W: f32 = 236.0;

pub fn card(ui: &Ui, g: &Guide) -> El {
    let id = g.id.clone();
    let meta = format!("{} · {}", plural(g.action_count(), "step", "steps"), ago(g.updated, ui.s.wall));
    let mut cover = col().child(common::thumb(ui, g.cover(), CARD_W - 2.0, 142.0));
    if g.recording {
        cover = cover.child(
            row()
                .absolute(10.0, 10.0)
                .gap(6.0)
                .center_y()
                .px(8.0)
                .py(3.0)
                .radius(10.0)
                .fill(theme::recording())
                .child(rune::el().size(6.0, 6.0).radius(3.0).fill(rune::Color::WHITE))
                .child(text("REC").font(ui.eyebrow()).color(rune::Color::WHITE)),
        );
    }
    col()
        .key(format!("guide-card-{}", g.id))
        .w(CARD_W)
        .radius(ui.k.radius.lg)
        .fill(ui.card_fill())
        .border(1.0, ui.line())
        .clip_rounded(ui.k.radius.lg)
        .hover(ui.k.c.surface_hover)
        .cursor(rune::Cursor::Pointer)
        .role("link")
        .label(g.title.clone())
        .focusable(true)
        .on_press(move |s: &mut App| s.go(Screen::Guide(id.clone())))
        .child(cover)
        .child(
            col()
                .gap(4.0)
                .px(14.0)
                .py(12.0)
                .child(text(g.title.clone()).font(ui.k.ty.ui_medium).color(ui.k.c.text_strong).max_lines(2).wrap())
                .child(text(meta).font(ui.k.ty.small).color(ui.k.c.text_muted)),
        )
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> El {
    let s = ui.s;
    let query = s.search.text.trim();
    let hits = search::guides(&s.lib.guides, query);
    let search_box = TextInput::new(&s.search)
        .placeholder("Search guides and steps")
        .leading_icon(&rune_kit::glyphs::SEARCH)
        .clear_button()
        .width(Some(300.0))
        .on_edit(|s: &mut App| &mut s.search)
        .build(ui.k)
        .key("guide-search");
    let actions = row()
        .gap(8.0)
        .child(
            rune_kit::Button::new("Record")
                .variant(rune_kit::ButtonVariant::Outline)
                .icon(&theme::RECORD)
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.start_recording(tx))
                .build(ui.k)
                .key("guides-record"),
        )
        .child(common::primary(ui, "New guide", Some(&rune_kit::glyphs::PLUS), |s: &mut App| s.new_guide()));
    let body = if s.lib.guides.is_empty() {
        common::empty(
            ui,
            &theme::GUIDE,
            "No guides yet",
            "Record a workflow in your browser or start a blank guide and drop screenshots onto it.",
            Some(common::primary(ui, "New guide", Some(&rune_kit::glyphs::PLUS), |s: &mut App| s.new_guide())),
        )
    } else if hits.is_empty() {
        common::empty(ui, &rune_kit::glyphs::SEARCH, "Nothing matches", &format!("No guide or step mentions “{query}”."), None)
    } else {
        let count = if query.is_empty() { plural(hits.len(), "guide", "guides") } else { format!("{} for “{query}”", plural(hits.len(), "result", "results")) };
        let grid = hits.iter().fold(row().w_full().flex_wrap().gap(16.0), |r, g| r.child(card(ui, g)));
        col()
            .w_full()
            .gap(16.0)
            .child(row().w_full().center_y().justify_between().child(search_box).child(Badge::new(count).variant(BadgeVariant::Subtle).build(ui.k)))
            .child(grid)
    };
    page(ui, "guides", common::title(ui, "Guides"), Some(common::subtitle(ui, "Step-by-step how-tos, captured from real clicks.")), Some(actions), body)
}
