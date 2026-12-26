use openscribe_core::export::Format;
use openscribe_core::model::{Guide, Rect, Step, StepKind, ago};
use rune::{Color, Cursor, El, Phase, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Menu, MenuItem, Placement};

use super::Ui;
use super::common::{self, ghost_icon, ico, pane, plural};
use super::edit;
use crate::state::{App, Confirm, Field, Modal, Screen};
use crate::theme;

pub const IMG_W: f32 = 640.0;

fn missing(ui: &Ui) -> common::Page {
    pane(
        ui,
        "missing",
        "Guides",
        true,
        Vec::new(),
        common::empty(
            ui,
            &theme::GUIDE,
            "This guide was deleted",
            "It's no longer in your library",
            Some(common::secondary(ui, "All guides", None, |s: &mut App| {
                s.go(Screen::Guides)
            })),
        ),
    )
}

fn header_actions(ui: &Ui, g: &Guide, layer: &mut Vec<El>) -> Vec<El> {
    let id = g.id.clone();
    let (c, d, e, f) = (id.clone(), id.clone(), id.clone(), id.clone());
    let sop = id.clone();
    let export = Menu::new("export-menu")
        .open(ui.s.menu.as_deref() == Some("export"))
        .placement(Placement::BottomEnd)
        .min_width(220.0)
        .trigger(
            Button::new("Export")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Small)
                .icon(&theme::EXPORT)
                .on_press(|s: &mut App| s.toggle_menu("export"))
                .build(ui.k)
                .key("export-trigger"),
        )
        .item(export_item(
            "PDF",
            "Ready to print, email or file",
            &id,
            Format::Pdf,
        ))
        .item(export_item(
            "Word document",
            "To edit in Word or Google Docs",
            &id,
            Format::Docx,
        ))
        .item(export_item(
            "HTML page",
            "One file with screenshots, ready to share",
            &id,
            Format::Html,
        ))
        .item(export_item(
            "Markdown",
            "For docs, wikis and repos",
            &id,
            Format::Markdown,
        ))
        .separator()
        .item(
            MenuItem::new("Copy steps as text").on_select_tx(move |s: &mut App, tx: &mut Tx| {
                s.menu = None;
                if s.still_recording(std::slice::from_ref(&c)) {
                    return;
                }
                if let Some(g) = s.lib.guide(&c) {
                    tx.copy(openscribe_core::export::guide_text(g));
                    s.notify("Steps copied", None);
                }
            }),
        )
        .on_close(|s: &mut App| s.menu = None)
        .build(ui.k, layer);
    let more = Menu::new("guide-more-menu")
        .open(ui.s.menu.as_deref() == Some("guide-more"))
        .placement(Placement::BottomEnd)
        .min_width(220.0)
        .trigger(
            ghost_icon(ui, &theme::MORE, "More actions", |s: &mut App| {
                s.toggle_menu("guide-more")
            })
            .key("guide-more-trigger"),
        )
        .item(
            MenuItem::new("Create SOP from this guide")
                .icon(&theme::SOP)
                .on_select(move |s: &mut App| {
                    s.menu = None;
                    s.open_new_sop(vec![sop.clone()])
                }),
        )
        .item(
            MenuItem::new("Add screenshots…")
                .icon(&theme::IMAGE)
                .on_select_tx(move |s: &mut App, tx: &mut Tx| {
                    s.menu = None;
                    pick_images(tx, d.clone());
                }),
        )
        .item(
            MenuItem::new("Duplicate")
                .icon(&theme::DUPLICATE)
                .on_select(move |s: &mut App| {
                    s.menu = None;
                    s.duplicate_guide(&e)
                }),
        )
        .separator()
        .item(
            MenuItem::new("Delete guide")
                .icon(&theme::TRASH)
                .danger(true)
                .on_select(move |s: &mut App| {
                    s.menu = None;
                    s.modal = Some(Modal::Confirm(Confirm::DeleteGuide(f.clone())))
                }),
        )
        .on_close(|s: &mut App| s.menu = None)
        .build(ui.k, layer);
    vec![export, more]
}

fn export_item(label: &str, description: &str, id: &str, format: Format) -> MenuItem {
    let id = id.to_string();
    MenuItem::new(label)
        .description(description)
        .on_select(move |s: &mut App| {
            s.menu = None;
            s.export_guide(&id, format)
        })
}

pub fn pick_images(tx: &mut Tx, guide: String) {
    let options = rune::FileDialogOptions {
        title: "Add screenshots".into(),
        filters: vec![(
            "Images".into(),
            vec!["png".into(), "jpg".into(), "jpeg".into()],
        )],
        ..Default::default()
    };
    tx.open_files(options, move |s: &mut App, result, _| match result {
        Ok(Some(files)) if !files.is_empty() => s.send(crate::worker::Cmd::Import { guide, files }),
        Ok(_) => {}
        Err(e) => s.fail(
            "Couldn't open the file picker",
            format!("{e:?}. You can also drag screenshots onto the guide."),
        ),
    });
}

fn title_block(ui: &Ui, g: &Guide) -> El {
    if ui.s.is_editing(&Field::GuideTitle)
        && let Some(e) = edit::line(ui, "guide-title", ui.h1(), "Guide title")
    {
        return e;
    }
    text(g.title.clone())
        .font(ui.h1())
        .color(ui.k.c.text_strong)
        .wrap()
        .key("guide-title")
        .cursor(Cursor::Text)
        .help("Click to rename")
        .on_press(|s: &mut App| s.focus_field(Field::GuideTitle))
}

fn description_block(ui: &Ui, g: &Guide) -> El {
    if ui.s.is_editing(&Field::GuideDescription)
        && let Some(e) = edit::area(ui, "guide-description", "What this guide helps someone do")
    {
        return e;
    }
    let (t, c) = if g.description.trim().is_empty() {
        ("Add a description".to_string(), ui.k.c.text_faint)
    } else {
        (g.description.clone(), ui.k.c.text_muted)
    };
    text(t)
        .key("guide-description")
        .font(ui.k.ty.body)
        .color(c)
        .wrap()
        .cursor(Cursor::Text)
        .on_press(|s: &mut App| s.focus_field(Field::GuideDescription))
}

fn meta(ui: &Ui, g: &Guide) -> El {
    let mut r = row().gap(12.0).center_y().flex_wrap();
    if g.recording {
        r = r.child(common::status(ui, theme::recording(), "Recording"));
    }
    r = r.child(
        text(format!(
            "{} · edited {}",
            plural(g.action_count(), "step", "steps"),
            ago(g.updated, ui.s.wall)
        ))
        .font(ui.description())
        .color(ui.k.c.text_muted),
    );
    for sop in ui.s.lib.sops_using(&g.id) {
        let id = sop.id.clone();
        r = r.child(
            row()
                .key(format!("used-in-{}", sop.id))
                .gap(5.0)
                .center_y()
                .cursor(Cursor::Pointer)
                .help("Open the SOP")
                .on_press(move |s: &mut App| s.go(Screen::Sop(id.clone())))
                .child(ico(ui, &theme::SOP, 12.0, ui.k.c.icon_muted))
                .child(
                    text(sop.title.clone())
                        .font(ui.description())
                        .color(ui.k.c.text_muted),
                ),
        );
    }
    r
}

fn shot(ui: &Ui, guide: &str, step: &Step) -> Option<El> {
    let name = step.image.as_ref()?;
    let (px, size) = ui.s.pixels(name)?;
    let aspect = size.map_or(10.0 / 16.0, |[w, h]| h as f32 / w.max(1) as f32);
    let (w, h) = (IMG_W, (IMG_W * aspect).round());
    let redacting = ui.s.redacting_step.as_deref() == Some(step.id.as_str());
    let mut frame = el()
        .key(format!("shot-{}", step.id))
        .size(w, h)
        .radius(ui.k.radius.lg)
        .clip_rounded(ui.k.radius.lg)
        .border(1.0, ui.k.c.border_weak)
        .fill(ui.k.c.layer_02)
        .child(el().w_full().h_full().pixels(&px));
    let at = |r: Rect| (r.x * w, r.y * h, r.w * w, r.h * h);
    if let Some(t) = step.target.filter(|t| !t.is_empty()) {
        let (x, y, bw, bh) = at(t);
        frame = frame.child(
            el().absolute(x - 3.0, y - 3.0)
                .size(bw + 6.0, bh + 6.0)
                .radius(6.0)
                .border(2.0, ui.accent())
                .a11y_hidden(),
        );
    }
    if let Some((cx, cy)) = step.click {
        let r = 18.0;
        frame = frame.child(
            el().absolute(cx * w - r, cy * h - r)
                .size(r * 2.0, r * 2.0)
                .radius(r)
                .fill(ui.accent().alpha(0.18))
                .border(3.0, ui.accent())
                .a11y_hidden(),
        );
    }
    let mut boxes: Vec<Rect> = step.redactions.clone();
    if let Some((sid, r)) = &ui.s.drawing
        && sid == &step.id
    {
        boxes.push(*r);
    }
    for (i, r) in boxes.iter().enumerate() {
        let (x, y, bw, bh) = at(*r);
        frame = frame.child(
            el().key(format!("redaction-{i}"))
                .absolute(x, y)
                .size(bw.max(1.0), bh.max(1.0))
                .radius(3.0)
                .fill(rune::oklch(0.44, 0.012, 286.0))
                .border(1.0, Color::WHITE.alpha(0.25))
                .a11y_hidden(),
        );
    }
    if redacting {
        let (g, sid) = (guide.to_string(), step.id.clone());
        frame = frame
            .cursor(Cursor::Crosshair)
            .border(2.0, ui.accent())
            .on_drag(move |s: &mut App, d: &mut rune::Drag, _: &mut Tx| {
                let (w, h) = (d.w.max(1.0), d.h.max(1.0));
                let r = Rect::from_corners((d.start_x / w, d.start_y / h), (d.x / w, d.y / h));
                match d.phase {
                    Phase::Down | Phase::Move => s.drawing = Some((sid.clone(), r)),
                    Phase::Up => {
                        s.drawing = None;
                        s.add_redaction(&g, &sid, r);
                    }
                }
            });
    }
    Some(frame)
}

fn step_controls(ui: &Ui, g: &Guide, i: usize, step: &Step) -> El {
    let (a, b, c, d, e) = (
        g.id.clone(),
        g.id.clone(),
        g.id.clone(),
        step.id.clone(),
        g.id.clone(),
    );
    let redacting = ui.s.redacting_step.as_deref() == Some(step.id.as_str());
    let mut r = row()
        .gap(2.0)
        .center_y()
        .group_opacity(if redacting { 1.0 } else { 0.0 }, 1.0);
    if step.image.is_some() {
        let sid = step.id.clone();
        let on = ui.s.redacting_step.as_deref() == Some(step.id.as_str());
        r = r.child(
            IconToggle::new(
                &theme::REDACT,
                if on {
                    "Done redacting"
                } else {
                    "Redact: drag over private details"
                },
                on,
            )
            .build(ui, move |s: &mut App| {
                s.redacting_step = if s.redacting_step.as_deref() == Some(sid.as_str()) {
                    None
                } else {
                    Some(sid.clone())
                }
            })
            .key(format!("redact-{}", step.id)),
        );
    }
    if i > 0 {
        r = r.child(
            ghost_icon(ui, &theme::UP, "Move up", move |s: &mut App| {
                s.move_step(&a, i, true)
            })
            .key(format!("up-{}", step.id)),
        );
    }
    if i + 1 < g.steps.len() {
        r = r.child(
            ghost_icon(ui, &theme::DOWN, "Move down", move |s: &mut App| {
                s.move_step(&b, i, false)
            })
            .key(format!("down-{}", step.id)),
        );
    }
    let sid = step.id.clone();
    r.child(
        ghost_icon(
            ui,
            &theme::TIP,
            "Add a tip after this",
            move |s: &mut App| s.add_step(&c, Some(i), StepKind::Tip),
        )
        .key(format!("tip-{}", step.id)),
    )
    .child(
        ghost_icon(ui, &theme::TRASH, "Delete step", move |s: &mut App| {
            s.delete_step(&e, &sid)
        })
        .key(format!("del-{d}")),
    )
}

struct IconToggle {
    icon: &'static rune::Icon,
    label: &'static str,
    on: bool,
}

impl IconToggle {
    fn new(icon: &'static rune::Icon, label: &'static str, on: bool) -> Self {
        IconToggle { icon, label, on }
    }
    fn build(self, ui: &Ui, f: impl Fn(&mut App) + 'static) -> El {
        rune_kit::IconButton::new(self.icon)
            .variant(if self.on {
                rune_kit::IconButtonVariant::Neutral
            } else {
                rune_kit::IconButtonVariant::GhostMuted
            })
            .control_size(ControlSize::Small)
            .pressed(self.on)
            .label(self.label)
            .help(self.label)
            .on_press(f)
            .build(ui.k)
    }
}

fn step_body(ui: &Ui, step: &Step, style: rune::TextStyle, color: Color) -> El {
    let field = Field::Step(step.id.clone());
    if ui.s.is_editing(&field)
        && let Some(e) = edit::line(
            ui,
            &format!("step-{}", step.id),
            style,
            "Describe this step",
        )
    {
        return e;
    }
    let sid = step.id.clone();
    common::step_text(ui, &step.text, style, color)
        .key(format!("text-{}", step.id))
        .grow(1.0)
        .shrink()
        .cursor(Cursor::Text)
        .on_press(move |s: &mut App| s.focus_field(Field::Step(sid.clone())))
}

fn step_card(ui: &Ui, g: &Guide, i: usize, step: &Step) -> El {
    let controls = step_controls(ui, g, i, step);
    match step.kind {
        StepKind::Action => {
            let n = g.step_number(i).unwrap_or(0);
            let badge = row()
                .size(24.0, 24.0)
                .radius(12.0)
                .center()
                .fill(ui.k.c.layer_02)
                .child(
                    text(n.to_string())
                        .font(ui.k.ty.small_medium)
                        .color(ui.k.c.text_base),
                );
            let mut content = col().grow(1.0).shrink().min_w(0.0).gap(12.0).child(
                row()
                    .w_full()
                    .min_h(24.0)
                    .gap(12.0)
                    .center_y()
                    .child(step_body(ui, step, ui.step(), ui.k.c.text_base))
                    .child(controls),
            );
            if let Some(img) = shot(ui, &g.id, step) {
                content = content.child(img);
            }
            if ui.s.redacting_step.as_deref() == Some(step.id.as_str()) {
                let (gid, sid) = (g.id.clone(), step.id.clone());
                content = content.child(
                    row()
                        .gap(10.0)
                        .center_y()
                        .child(
                            text("Drag over anything private")
                                .font(ui.description())
                                .color(ui.k.c.text_muted),
                        )
                        .child(common::ghost(
                            ui,
                            "Clear redactions",
                            None,
                            move |s: &mut App| s.clear_redactions(&gid, &sid),
                        )),
                );
            }
            row()
                .key(format!("step-{}", step.id))
                .w_full()
                .gap(12.0)
                .items_start()
                .py(4.0)
                .hover_group()
                .child(badge)
                .child(content)
        }
        StepKind::Tip | StepKind::Alert => {
            let tip = step.kind == StepKind::Tip;
            let tone = if tip { ui.k.c.success } else { ui.k.c.warning };
            row()
                .key(format!("step-{}", step.id))
                .hover_group()
                .gap(12.0)
                .items_start()
                .px(12.0)
                .py(10.0)
                .ml(36.0)
                .radius(ui.k.radius.md)
                .fill(tone.bg)
                .child(
                    ico(
                        ui,
                        if tip { &theme::TIP } else { &theme::ALERT },
                        16.0,
                        tone.icon,
                    )
                    .mt(2.0),
                )
                .child(step_body(ui, step, ui.step(), tone.fg))
                .child(controls)
        }
        StepKind::Heading => row()
            .key(format!("step-{}", step.id))
            .hover_group()
            .w_full()
            .gap(12.0)
            .center_y()
            .pt(12.0)
            .child(step_body(ui, step, ui.h2(), ui.k.c.text_strong))
            .child(controls),
    }
}

fn add_bar(ui: &Ui, g: &Guide) -> El {
    let add = |label: &str, i: &'static rune::Icon, kind: StepKind| {
        let id = g.id.clone();
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .icon(i)
            .on_press(move |s: &mut App| s.add_step(&id, None, kind))
            .build(ui.k)
            .key(format!("add-{}", kind.as_str()))
    };
    let id = g.id.clone();
    row()
        .key("add-bar")
        .gap(2.0)
        .center_y()
        .flex_wrap()
        .ml(32.0)
        .child(add("Step", &rune_kit::glyphs::PLUS, StepKind::Action))
        .child(add("Tip", &theme::TIP, StepKind::Tip))
        .child(add("Alert", &theme::ALERT, StepKind::Alert))
        .child(add("Heading", &theme::HEADING, StepKind::Heading))
        .child(
            Button::new("Screenshots…")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .icon(&theme::IMAGE)
                .on_press(move |_: &mut App, tx: &mut Tx| pick_images(tx, id.clone()))
                .build(ui.k)
                .key("add-images"),
        )
}

pub fn view(ui: &Ui, id: &str, layer: &mut Vec<El>) -> common::Page {
    let Some(g) = ui.s.lib.guide(id) else {
        return missing(ui);
    };
    let mut steps = col().w_full().gap(20.0);
    if g.steps.is_empty() {
        steps = steps.child(common::empty(
            ui,
            &theme::IMAGE,
            if g.recording {
                "Waiting for your first click"
            } else {
                "No steps yet"
            },
            if g.recording {
                "Each click shows up here"
            } else {
                "Add a step, or drop screenshots here"
            },
            None,
        ));
    }
    for (i, step) in g.steps.iter().enumerate() {
        steps = steps.child(step_card(ui, g, i, step));
    }
    let head = col()
        .w_full()
        .gap(6.0)
        .child(title_block(ui, g))
        .child(description_block(ui, g))
        .child(meta(ui, g).mt(4.0));
    let body = col()
        .w_full()
        .max_w(common::CONTENT_W)
        .px(common::ROW_PX)
        .pt(8.0)
        .gap(28.0)
        .child(head)
        .child(steps)
        .child(add_bar(ui, g));
    let gid = g.id.clone();
    let actions = header_actions(ui, g, layer);
    let mut page = pane(ui, "guide", "Guides", true, actions, body);
    page.body = page.body.on_drop_files(
        move |s: &mut App, files: &[std::path::PathBuf], _: &mut Tx| {
            s.send(crate::worker::Cmd::Import {
                guide: gid.clone(),
                files: files.to_vec(),
            });
        },
    );
    page
}
