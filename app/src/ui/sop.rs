use openscribe_core::export::Format;
use openscribe_core::model::{Section, SectionBody, Sop, SopStatus, date};
use rune::{Cursor, El, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Menu, MenuItem, Placement, SegmentedControl};

use super::Ui;
use super::common::{self, ghost_icon, ico, pane};
use super::edit;
use crate::state::{App, Confirm, Field, Meta, Modal, Screen};
use crate::theme;

fn status_menu(ui: &Ui, sop: &Sop, layer: &mut Vec<El>) -> El {
    let mut m = Menu::new("status-menu")
        .open(ui.s.menu.as_deref() == Some("status"))
        .placement(Placement::BottomEnd)
        .min_width(240.0)
        .trigger(
            Button::new(match sop.status {
                SopStatus::Draft => "Submit for review",
                SopStatus::InReview => "Review",
                SopStatus::Approved => "Approved",
                SopStatus::Archived => "Archived",
            })
            .variant(if sop.status == SopStatus::InReview {
                ButtonVariant::Submit
            } else {
                ButtonVariant::Outline
            })
            .control_size(ControlSize::Small)
            .icon(&rune_kit::glyphs::CHEVRON_DOWN)
            .on_press(|s: &mut App| s.toggle_menu("status"))
            .build(ui.k)
            .key("status-trigger"),
        );
    let options: [(SopStatus, &str); 4] = [
        (SopStatus::InReview, "Ask a reviewer to check it"),
        (SopStatus::Approved, "Publish as the next major version"),
        (SopStatus::Draft, "Keep editing"),
        (SopStatus::Archived, "Retire it but keep the record"),
    ];
    for (status, blurb) in options {
        let id = sop.id.clone();
        let label = match status {
            SopStatus::InReview => "Submit for review",
            SopStatus::Approved => "Approve",
            SopStatus::Draft => "Back to draft",
            SopStatus::Archived => "Archive",
        };
        m = m.item(
            MenuItem::new(label)
                .description(blurb)
                .checked(sop.status == status)
                .on_select(move |s: &mut App| s.set_sop_status(&id, status)),
        );
    }
    m.on_close(|s: &mut App| s.menu = None).build(ui.k, layer)
}

fn header_actions(ui: &Ui, sop: &Sop, layer: &mut Vec<El>) -> Vec<El> {
    let (a, c) = (sop.id.clone(), sop.id.clone());
    let export = Menu::new("sop-export-menu")
        .open(ui.s.menu.as_deref() == Some("sop-export"))
        .placement(Placement::BottomEnd)
        .min_width(220.0)
        .trigger(
            ghost_icon(ui, &theme::EXPORT, "Export", |s: &mut App| {
                s.toggle_menu("sop-export")
            })
            .key("sop-export-trigger"),
        )
        .item(export_item(
            "PDF",
            "Ready to print, sign off or file",
            &a,
            Format::Pdf,
        ))
        .item(export_item(
            "Word document",
            "To edit or file in a document system",
            &a,
            Format::Docx,
        ))
        .item(export_item(
            "HTML page",
            "One file with every screenshot",
            &a,
            Format::Html,
        ))
        .item(export_item(
            "Markdown",
            "For wikis and repos",
            &a,
            Format::Markdown,
        ))
        .on_close(|s: &mut App| s.menu = None)
        .build(ui.k, layer);
    vec![
        status_menu(ui, sop, layer),
        export,
        ghost_icon(ui, &theme::TRASH, "Delete SOP…", move |s: &mut App| {
            s.modal = Some(Modal::Confirm(Confirm::DeleteSop(c.clone())))
        })
        .key("sop-delete"),
    ]
}

fn export_item(label: &str, description: &str, id: &str, format: Format) -> MenuItem {
    let id = id.to_string();
    MenuItem::new(label)
        .description(description)
        .on_select(move |s: &mut App| {
            s.menu = None;
            s.export_sop(&id, format)
        })
}

fn title_block(ui: &Ui, sop: &Sop) -> El {
    let title = if ui.s.is_editing(&Field::SopTitle)
        && let Some(e) = edit::line(ui, "sop-title", ui.h1(), "SOP title")
    {
        e
    } else {
        text(sop.title.clone())
            .font(ui.h1())
            .color(ui.k.c.text_strong)
            .wrap()
            .key("sop-title")
            .cursor(Cursor::Text)
            .on_press(|s: &mut App| s.focus_field(Field::SopTitle))
    };
    col().w_full().gap(6.0).child(title).child(
        row()
            .gap(12.0)
            .center_y()
            .child(common::status_tag(ui, sop.status))
            .child(
                text(format!("v{}", sop.version))
                    .font(ui.description())
                    .color(ui.k.c.text_muted),
            ),
    )
}

fn meta_value(ui: &Ui, sop: &Sop, m: Meta, placeholder: &str) -> El {
    let field = Field::SopMeta(m);
    if ui.s.is_editing(&field)
        && let Some(e) = edit::line(ui, &format!("meta-{m:?}"), ui.k.ty.ui, placeholder)
    {
        return e;
    }
    let v = match m {
        Meta::Code => &sop.code,
        Meta::Owner => &sop.owner,
        Meta::Department => &sop.department,
    };
    let (t, c) = if v.is_empty() {
        (placeholder.to_string(), ui.k.c.text_faint)
    } else {
        (v.clone(), ui.k.c.text_strong)
    };
    text(t)
        .key(format!("meta-{m:?}"))
        .font(ui.k.ty.ui)
        .color(c)
        .truncate()
        .cursor(Cursor::Text)
        .on_press(move |s: &mut App| s.focus_field(Field::SopMeta(m)))
}

fn properties(ui: &Ui, sop: &Sop) -> El {
    const CYCLES: [u32; 4] = [3, 6, 12, 24];
    let picked = CYCLES.iter().position(|c| *c == sop.review_months);
    let id = sop.id.clone();
    let cycle = SegmentedControl::new(&["3 mo", "6 mo", "1 yr", "2 yr"], picked)
        .on_pick(move |s: &mut App, i, _| {
            let months = CYCLES[i.min(CYCLES.len() - 1)];
            s.update_sop(&id, |x| x.review_months = months)
        })
        .build(ui.k)
        .key("review-cycle");
    let next = sop.next_review().map_or("After approval".to_string(), date);
    let v = |t: String| text(t).font(ui.k.ty.ui).color(ui.k.c.text_base);
    let fact = |key: &str, label: &str, value: El| {
        row()
            .key(key.to_string())
            .w_full()
            .min_h(44.0)
            .px(common::ROW_PX)
            .gap(12.0)
            .center_y()
            .child(
                text(label.to_string())
                    .font(ui.k.ty.ui)
                    .color(ui.k.c.text_muted)
                    .w(120.0),
            )
            .child(row().grow(1.0).shrink().min_w(0.0).child(value))
    };
    common::card(
        ui,
        "sop-properties",
        vec![
            fact(
                "fact-code",
                "Document ID",
                meta_value(ui, sop, Meta::Code, "SOP-001"),
            ),
            fact(
                "fact-owner",
                "Owner",
                meta_value(ui, sop, Meta::Owner, "Who keeps it current"),
            ),
            fact(
                "fact-dept",
                "Department",
                meta_value(ui, sop, Meta::Department, "Team or function"),
            ),
            fact("fact-cycle", "Review every", cycle),
            fact("fact-next", "Next review", v(next)),
            fact("fact-updated", "Last updated", v(date(sop.updated))),
        ],
    )
}

fn text_lines(ui: &Ui, body: &str) -> El {
    let mut c = col().w_full().gap(6.0);
    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            c = c.child(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_start()
                    .child(
                        el().size(5.0, 5.0)
                            .radius(2.5)
                            .fill(ui.k.c.text_muted)
                            .mt(9.0),
                    )
                    .child(
                        common::step_text(ui, item, ui.step(), ui.k.c.text_base)
                            .grow(1.0)
                            .shrink(),
                    ),
            );
        } else {
            c = c.child(common::step_text(ui, line, ui.step(), ui.k.c.text_base));
        }
    }
    c
}

fn procedure(ui: &Ui, sop: &Sop, section: &Section, ids: &[String]) -> El {
    let mut c = col().w_full().gap(12.0);
    let mut number = 0;
    for gid in ids {
        let Some(g) = ui.s.lib.guide(gid) else {
            continue;
        };
        let open = g.id.clone();
        let (sid, secid, rm) = (sop.id.clone(), section.id.clone(), g.id.clone());
        let head = row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(common::thumb(ui, g.cover(), 64.0, 40.0))
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .gap(2.0)
                    .child(
                        text(g.title.clone())
                            .font(ui.k.ty.ui_medium)
                            .color(ui.k.c.text_base)
                            .truncate(),
                    )
                    .child(
                        text(common::plural(g.action_count(), "step", "steps"))
                            .font(ui.description())
                            .color(ui.k.c.text_muted),
                    ),
            )
            .child(ghost_icon(
                ui,
                &theme::LINK,
                "Open guide",
                move |s: &mut App| s.go(Screen::Guide(open.clone())),
            ))
            .child(ghost_icon(
                ui,
                &rune_kit::glyphs::CLOSE,
                "Remove from procedure",
                move |s: &mut App| {
                    let keep: Vec<String> = s
                        .lib
                        .sop(&sid)
                        .and_then(|x| x.sections.iter().find(|y| y.id == secid))
                        .map_or(Vec::new(), |y| match &y.body {
                            SectionBody::Guides(v) => {
                                v.iter().filter(|x| **x != rm).cloned().collect()
                            }
                            SectionBody::Text(_) => Vec::new(),
                        });
                    s.set_section_guides(&sid, &secid, keep);
                },
            ));
        let mut steps = col().w_full().gap(8.0).pl(76.0);
        for (i, step) in g.steps.iter().enumerate() {
            let line = match g.step_number(i) {
                Some(_) => {
                    number += 1;
                    row()
                        .w_full()
                        .gap(10.0)
                        .items_start()
                        .child(
                            text(format!("{number}."))
                                .font(ui.k.ty.ui_medium)
                                .color(ui.k.c.text_muted)
                                .w(24.0),
                        )
                        .child(
                            common::step_text(ui, &step.text, ui.k.ty.ui, ui.k.c.text_base)
                                .grow(1.0)
                                .shrink(),
                        )
                }
                None => row()
                    .w_full()
                    .gap(10.0)
                    .items_start()
                    .child(el().w(24.0))
                    .child(
                        common::step_text(ui, &step.text, ui.k.ty.ui, ui.k.c.text_muted)
                            .grow(1.0)
                            .shrink(),
                    ),
            };
            steps = steps.child(line);
        }
        c = c.child(
            common::raised(ui, &format!("proc-{}", g.id))
                .gap(12.0)
                .padding(common::ROW_PX)
                .child(head)
                .child(steps),
        );
    }
    let (sid, secid) = (sop.id.clone(), section.id.clone());
    let picked = ids.to_vec();
    c.child(
        row().child(
            Button::new(if ids.is_empty() {
                "Add guides"
            } else {
                "Add or reorder guides"
            })
            .variant(ButtonVariant::Outline)
            .control_size(ControlSize::Small)
            .icon(&rune_kit::glyphs::PLUS)
            .on_press(move |s: &mut App| {
                s.modal = Some(Modal::AddGuides {
                    sop: sid.clone(),
                    section: secid.clone(),
                    picked: picked.clone(),
                })
            })
            .build(ui.k)
            .key(format!("add-guides-{}", section.id)),
        ),
    )
}

fn section(ui: &Ui, sop: &Sop, i: usize, section: &Section) -> El {
    let title_field = Field::SectionTitle(section.id.clone());
    let title = if ui.s.is_editing(&title_field)
        && let Some(e) = edit::line(
            ui,
            &format!("sec-title-{}", section.id),
            ui.h2(),
            "Section title",
        ) {
        e
    } else {
        let sid = section.id.clone();
        text(section.title.clone())
            .key(format!("sec-title-{}", section.id))
            .font(ui.h2())
            .color(ui.k.c.text_strong)
            .grow(1.0)
            .shrink()
            .cursor(Cursor::Text)
            .on_press(move |s: &mut App| s.focus_field(Field::SectionTitle(sid.clone())))
    };
    let (a, b, c, d) = (
        sop.id.clone(),
        sop.id.clone(),
        sop.id.clone(),
        section.id.clone(),
    );
    let mut controls = row().gap(2.0);
    if i > 0 {
        controls = controls.child(ghost_icon(
            ui,
            &theme::UP,
            "Move section up",
            move |s: &mut App| s.move_section(&a, i, true),
        ));
    }
    if i + 1 < sop.sections.len() {
        controls = controls.child(ghost_icon(
            ui,
            &theme::DOWN,
            "Move section down",
            move |s: &mut App| s.move_section(&b, i, false),
        ));
    }
    controls = controls.child(ghost_icon(
        ui,
        &theme::TRASH,
        "Delete section",
        move |s: &mut App| s.delete_section(&c, &d),
    ));
    let body = match &section.body {
        SectionBody::Guides(ids) => procedure(ui, sop, section, ids),
        SectionBody::Text(t) => {
            let field = Field::SectionBody(section.id.clone());
            if ui.s.is_editing(&field)
                && let Some(e) = edit::area(
                    ui,
                    &format!("sec-body-{}", section.id),
                    "Write this section. Start lines with - for a list.",
                )
            {
                e
            } else {
                let sid = section.id.clone();
                let inner = if t.trim().is_empty() {
                    text("Click to write this section")
                        .font(ui.step())
                        .color(ui.k.c.text_faint)
                } else {
                    text_lines(ui, t)
                };
                col()
                    .key(format!("sec-body-{}", section.id))
                    .w_full()
                    .cursor(Cursor::Text)
                    .on_press(move |s: &mut App| s.focus_field(Field::SectionBody(sid.clone())))
                    .child(inner)
            }
        }
    };
    let tag = matches!(section.body, SectionBody::Guides(_)).then(|| {
        ico(ui, &theme::GUIDE, 14.0, ui.k.c.icon_muted).help("Procedure: steps from guides")
    });
    let mut head = row().w_full().gap(8.0).center_y();
    if let Some(t) = tag {
        head = head.child(t);
    }
    col()
        .key(format!("section-{}", section.id))
        .w_full()
        .gap(10.0)
        .hover_group()
        .child(head.child(title).child(controls.group_opacity(0.0, 1.0)))
        .child(body)
}

fn history(ui: &Ui, sop: &Sop) -> El {
    let rows = sop
        .revisions
        .iter()
        .rev()
        .enumerate()
        .map(|(i, r)| {
            row()
                .key(format!("rev-{i}"))
                .w_full()
                .min_h(40.0)
                .px(common::ROW_PX)
                .gap(12.0)
                .center_y()
                .child(
                    text(format!("v{}", r.version))
                        .font(ui.k.ty.ui_medium)
                        .color(ui.k.c.text_base)
                        .w(56.0),
                )
                .child(
                    text(r.note.clone())
                        .font(ui.k.ty.ui)
                        .color(ui.k.c.text_base)
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                )
                .child(
                    text(date(r.date))
                        .font(ui.description())
                        .color(ui.k.c.text_faint),
                )
        })
        .collect();
    common::section(ui, "sop-history", "Revisions", rows)
}

pub fn view(ui: &Ui, id: &str, layer: &mut Vec<El>) -> common::Page {
    let Some(sop) = ui.s.lib.sop(id) else {
        return pane(
            ui,
            "missing",
            "SOPs",
            true,
            Vec::new(),
            common::empty(
                ui,
                &theme::SOP,
                "This SOP was deleted",
                "It's no longer in your library",
                Some(common::secondary(ui, "All SOPs", None, |s: &mut App| {
                    s.go(Screen::Sops)
                })),
            ),
        );
    };
    let mut body = col()
        .w_full()
        .max_w(common::CONTENT_W)
        .gap(28.0)
        .pt(8.0)
        .child(title_block(ui, sop).px(common::ROW_PX))
        .child(properties(ui, sop));
    if sop.status == SopStatus::Approved {
        body = body.child(
            rune_kit::Callout::success()
                .title(format!("Approved · v{}", sop.version))
                .description("Edits start the next draft")
                .build(ui.k),
        );
    }
    for (i, s) in sop.sections.iter().enumerate() {
        body = body.child(section(ui, sop, i, s).px(common::ROW_PX));
    }
    let (a, b) = (sop.id.clone(), sop.id.clone());
    body = body
        .child(
            row()
                .gap(4.0)
                .px(common::ROW_PX - 8.0)
                .child(common::ghost(
                    ui,
                    "Text section",
                    Some(&rune_kit::glyphs::PLUS),
                    move |s: &mut App| s.add_section(&a),
                ))
                .child(common::ghost(
                    ui,
                    "Procedure",
                    Some(&rune_kit::glyphs::PLUS),
                    move |s: &mut App| s.add_procedure(&b),
                )),
        )
        .child(history(ui, sop));
    let actions = header_actions(ui, sop, layer);
    pane(ui, "sop", "SOPs", true, actions, body)
}
