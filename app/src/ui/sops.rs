use openscribe_core::model::{Sop, ago};
use openscribe_core::search;
use rune::{Cursor, El, col, row, text};
use rune_kit::TextInput;

use super::Ui;
use super::common::{self, ico, page};
use crate::state::{App, Screen};
use crate::theme;

fn sop_row(ui: &Ui, sop: &Sop, first: bool) -> El {
    let id = sop.id.clone();
    let mut sub = vec![format!("v{}", sop.version)];
    if !sop.owner.is_empty() {
        sub.push(sop.owner.clone());
    }
    let n = sop.guide_ids().count();
    sub.push(common::plural(n, "guide", "guides"));
    sub.push(format!("edited {}", ago(sop.updated, ui.s.wall)));
    let mut r = row()
        .key(format!("sop-row-{}", sop.id))
        .w_full()
        .gap(14.0)
        .center_y()
        .px(18.0)
        .py(14.0)
        .hover(ui.k.c.surface_hover)
        .cursor(Cursor::Pointer)
        .role("link")
        .label(sop.title.clone())
        .focusable(true)
        .on_press(move |s: &mut App| s.go(Screen::Sop(id.clone())))
        .child(common::icon_tile(ui, &theme::SOP, ui.accent(), 34.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(3.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(text(sop.title.clone()).font(ui.k.ty.ui_medium).color(ui.k.c.text_strong).truncate())
                        .child(if sop.code.is_empty() { rune::el() } else { text(sop.code.clone()).font(ui.k.ty.small).color(ui.k.c.text_faint) }),
                )
                .child(text(sub.join(" · ")).font(ui.k.ty.small).color(ui.k.c.text_muted).truncate()),
        )
        .child(common::status_badge(ui, sop.status))
        .child(ico(ui, &rune_kit::glyphs::CHEVRON_RIGHT, 14.0, ui.k.c.icon_faint));
    if !first {
        r = r.border_sides([1.0, 0.0, 0.0, 0.0], ui.line());
    }
    r
}

pub fn view(ui: &Ui, _layer: &mut Vec<El>) -> El {
    let s = ui.s;
    let query = s.sop_search.text.trim();
    let hits = search::sops(&s.lib.sops, query);
    let actions = common::primary(ui, "New SOP", Some(&rune_kit::glyphs::PLUS), |s: &mut App| s.open_new_sop(Vec::new()));
    let body = if s.lib.sops.is_empty() {
        common::empty(
            ui,
            &theme::SOP,
            "Standardise how work gets done",
            "An SOP wraps your guides with purpose, scope, owners and an approval trail. Start from a template.",
            Some(common::primary(ui, "Create your first SOP", Some(&rune_kit::glyphs::PLUS), |s: &mut App| s.open_new_sop(Vec::new()))),
        )
    } else {
        let search_box = TextInput::new(&s.sop_search)
            .placeholder("Search SOPs")
            .leading_icon(&rune_kit::glyphs::SEARCH)
            .clear_button()
            .width(Some(300.0))
            .on_edit(|s: &mut App| &mut s.sop_search)
            .build(ui.k)
            .key("sop-search");
        let list = if hits.is_empty() {
            common::empty(ui, &rune_kit::glyphs::SEARCH, "Nothing matches", &format!("No SOP mentions “{query}”."), None)
        } else {
            hits.iter()
                .enumerate()
                .fold(col().w_full().radius(ui.k.radius.lg).border(1.0, ui.line()).fill(ui.card_fill()).clip_rounded(ui.k.radius.lg), |c, (i, sop)| c.child(sop_row(ui, sop, i == 0)))
        };
        col().w_full().gap(16.0).child(search_box).child(list)
    };
    page(ui, "sops", common::title(ui, "Standard operating procedures"), Some(common::subtitle(ui, "Owned, versioned and approved — built from your guides.")), Some(actions), body)
}
