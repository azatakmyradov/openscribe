use openscribe_core::model::FeedbackKind;
use openscribe_core::sop::Template;
use openscribe_native::Permission;
use rune::{El, Tx, col, row, text};
use rune_kit::{
    Badge, BadgeVariant, Button, ButtonVariant, Checkbox, Dialog, Field as FormField,
    SegmentedControl, TextArea, TextInput,
};

use super::Ui;
use super::common::{self, ico};
use crate::state::{App, Confirm, Modal, Report};
use crate::theme;

fn close(s: &mut App) {
    s.modal = None;
}

fn footer(ui: &Ui, confirm: El) -> El {
    row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(close)
                .build(ui.k)
                .key("dialog-cancel"),
        )
        .child(confirm)
}

fn report(ui: &Ui, r: &Report, layer: &mut Vec<El>) {
    let kinds: Vec<&str> = FeedbackKind::ALL.iter().map(|k| k.label()).collect();
    let picked = FeedbackKind::ALL.iter().position(|k| *k == r.kind);
    let kind = SegmentedControl::new(&kinds, picked)
        .width(Some(300.0))
        .on_pick(|s: &mut App, i, _| {
            if let Some(Modal::Report(r)) = &mut s.modal {
                r.kind = FeedbackKind::ALL[i.min(2)];
            }
        })
        .build(ui.k)
        .key("report-kind");
    let (title_ph, body_ph) = match r.kind {
        FeedbackKind::Bug => ("Export button does nothing", "What happened?"),
        FeedbackKind::Idea => (
            "Let me reorder steps by dragging",
            "What would this help you do?",
        ),
        FeedbackKind::Question => (
            "How do I share a guide with my team?",
            "What are you trying to do?",
        ),
    };
    let title = TextInput::new(&r.title)
        .width(None)
        .placeholder(title_ph)
        .label("Title")
        .invalid(r.tried && r.title.text.trim().is_empty())
        .on_edit_opt(|s: &mut App| match &mut s.modal {
            Some(Modal::Report(r)) => Some(&mut r.title),
            _ => None,
        })
        .on_submit(|s: &mut App, _| s.submit_report())
        .build(ui.k)
        .key("report-title");
    let body = TextArea::new(&r.body)
        .width(None)
        .auto_grow(4, 10)
        .placeholder(body_ph)
        .label("Details")
        .on_edit_opt(|s: &mut App| match &mut s.modal {
            Some(Modal::Report(r)) => Some(&mut r.body),
            _ => None,
        })
        .build(ui.k)
        .key("report-body");
    let diag = Checkbox::new(r.diagnostics)
        .label("Attach diagnostics")
        .on_toggle(|s: &mut App| {
            if let Some(Modal::Report(r)) = &mut s.modal {
                r.diagnostics = !r.diagnostics;
            }
        })
        .build(ui.k)
        .key("report-diagnostics");
    let error = (r.tried && r.title.text.trim().is_empty()).then_some("Give it a short title");
    let form = col()
        .w_full()
        .gap(16.0)
        .child(kind)
        .child(
            FormField::new()
                .label("Title")
                .error_opt(error)
                .control(title)
                .build(ui.k),
        )
        .child(FormField::new().label("Details").control(body).build(ui.k))
        .child(diag);
    let submit = Button::new("Save report")
        .variant(ButtonVariant::Submit)
        .on_press(|s: &mut App| s.submit_report())
        .build(ui.k)
        .key("report-submit");
    Dialog::new("report", "Report an issue")
        .width(520.0)
        .fit()
        .body_padded(true)
        .open(true)
        .on_close(close)
        .child(form)
        .footer(footer(ui, submit))
        .build(ui.k, layer);
}

fn new_sop(ui: &Ui, n: &crate::state::NewSop, layer: &mut Vec<El>) {
    let mut templates = col().w_full().gap(8.0);
    for t in Template::ALL {
        let on = n.template == t;
        templates = templates.child(
            row()
                .key(format!("template-{t:?}"))
                .w_full()
                .gap(12.0)
                .center_y()
                .padding(12.0)
                .radius(ui.k.radius.md)
                .border(
                    if on { 2.0 } else { 1.0 },
                    if on { ui.accent() } else { ui.line() },
                )
                .fill(if on { ui.accent_soft() } else { ui.card_fill() })
                .hover(ui.k.c.surface_hover)
                .cursor(rune::Cursor::Pointer)
                .role("radio")
                .checked(on)
                .label(t.label())
                .focusable(true)
                .on_press(move |s: &mut App| {
                    if let Some(Modal::NewSop(n)) = &mut s.modal {
                        n.template = t;
                    }
                })
                .child(
                    col()
                        .grow(1.0)
                        .gap(2.0)
                        .child(
                            text(t.label())
                                .font(ui.k.ty.ui_medium)
                                .color(ui.k.c.text_strong),
                        )
                        .child(text(t.blurb()).font(ui.k.ty.small).color(ui.k.c.text_muted)),
                ),
        );
    }
    let title = TextInput::new(&n.title)
        .width(None)
        .placeholder("e.g. Processing a refund")
        .label("SOP title")
        .invalid(n.tried && n.title.text.trim().is_empty())
        .on_edit_opt(|s: &mut App| match &mut s.modal {
            Some(Modal::NewSop(n)) => Some(&mut n.title),
            _ => None,
        })
        .on_submit(|s: &mut App, _| s.create_sop())
        .build(ui.k)
        .key("sop-new-title");
    let error = (n.tried && n.title.text.trim().is_empty()).then_some("Name the procedure");
    let mut form = col()
        .w_full()
        .gap(16.0)
        .child(
            FormField::new()
                .label("Title")
                .error_opt(error)
                .control(title)
                .build(ui.k),
        )
        .child(templates);
    if !n.guides.is_empty() {
        let names: Vec<String> = n
            .guides
            .iter()
            .filter_map(|g| ui.s.lib.guide(g).map(|g| g.title.clone()))
            .collect();
        form = form.child(
            row()
                .gap(8.0)
                .center_y()
                .child(ico(ui, &theme::GUIDE, 14.0, ui.accent()))
                .child(
                    text(format!("Procedure: {}", names.join(", ")))
                        .font(ui.k.ty.small)
                        .color(ui.k.c.text_muted)
                        .wrap(),
                ),
        );
    }
    let submit = Button::new("Create SOP")
        .variant(ButtonVariant::Submit)
        .on_press(|s: &mut App| s.create_sop())
        .build(ui.k)
        .key("sop-create");
    Dialog::new("new-sop", "New SOP")
        .width(520.0)
        .fit()
        .body_padded(true)
        .open(true)
        .on_close(close)
        .child(form)
        .footer(footer(ui, submit))
        .build(ui.k, layer);
}

fn add_guides(ui: &Ui, sop: &str, section: &str, picked: &[String], layer: &mut Vec<El>) {
    let mut list = col().w_full().gap(6.0);
    if ui.s.lib.guides.is_empty() {
        list = list.child(
            text("You have no guides yet. Record one first.")
                .font(ui.k.ty.body)
                .color(ui.k.c.text_muted),
        );
    }
    for g in &ui.s.lib.guides {
        let pos = picked.iter().position(|p| p == &g.id);
        let gid = g.id.clone();
        let mark = match pos {
            Some(i) => row()
                .size(22.0, 22.0)
                .radius(11.0)
                .center()
                .fill(ui.accent())
                .child(
                    text((i + 1).to_string())
                        .font(ui.k.ty.small_medium)
                        .color(rune::Color::WHITE),
                ),
            None => row()
                .size(22.0, 22.0)
                .radius(11.0)
                .border(1.5, ui.k.c.border_base),
        };
        list = list.child(
            row()
                .key(format!("pick-{}", g.id))
                .w_full()
                .gap(12.0)
                .center_y()
                .padding(10.0)
                .radius(ui.k.radius.md)
                .hover(ui.k.c.surface_hover)
                .cursor(rune::Cursor::Pointer)
                .role("checkbox")
                .checked(pos.is_some())
                .label(g.title.clone())
                .focusable(true)
                .on_press(move |s: &mut App| {
                    if let Some(Modal::AddGuides { picked, .. }) = &mut s.modal {
                        if let Some(i) = picked.iter().position(|p| *p == gid) {
                            picked.remove(i);
                        } else {
                            picked.push(gid.clone());
                        }
                    }
                })
                .child(mark)
                .child(common::thumb(ui, g.cover(), 56.0, 36.0))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .gap(2.0)
                        .child(
                            text(g.title.clone())
                                .font(ui.k.ty.ui_medium)
                                .color(ui.k.c.text_strong)
                                .truncate(),
                        )
                        .child(
                            text(common::plural(g.action_count(), "step", "steps"))
                                .font(ui.k.ty.small)
                                .color(ui.k.c.text_muted),
                        ),
                ),
        );
    }
    let (sop, section) = (sop.to_string(), section.to_string());
    let submit = Button::new(format!(
        "Use {}",
        common::plural(picked.len(), "guide", "guides")
    ))
    .variant(ButtonVariant::Submit)
    .on_press(move |s: &mut App| {
        if let Some(Modal::AddGuides { picked, .. }) = s.modal.take() {
            s.set_section_guides(&sop, &section, picked);
        }
    })
    .build(ui.k)
    .key("guides-apply");
    Dialog::new("add-guides", "Guides in this procedure")
        .description("Pick in run order")
        .width(540.0)
        .height(520.0)
        .body_padded(true)
        .open(true)
        .on_close(close)
        .child(list)
        .footer(footer(ui, submit))
        .build(ui.k, layer);
}

fn confirm(ui: &Ui, c: &Confirm, layer: &mut Vec<El>) {
    let (title, body) = match c {
        Confirm::DeleteGuide(id) => {
            let name =
                ui.s.lib
                    .guide(id)
                    .map_or("this guide".into(), |g| format!("“{}”", g.title));
            let used = ui.s.lib.sops_using(id).len();
            let extra = if used > 0 {
                format!(
                    " It's also removed from {}.",
                    common::plural(used, "SOP", "SOPs")
                )
            } else {
                String::new()
            };
            (
                "Delete guide?",
                format!("{name} and its screenshots will be deleted.{extra} This can't be undone."),
            )
        }
        Confirm::DeleteSop(id) => (
            "Delete SOP?",
            format!(
                "{} and its revision history will be deleted. Its guides stay.",
                ui.s.lib
                    .sop(id)
                    .map_or("This SOP".into(), |s| format!("“{}”", s.title))
            ),
        ),
    };
    let c = c.clone();
    let submit = Button::new("Delete")
        .variant(ButtonVariant::Danger)
        .on_press(move |s: &mut App| {
            s.modal = None;
            match &c {
                Confirm::DeleteGuide(id) => s.delete_guide(id),
                Confirm::DeleteSop(id) => s.delete_sop(id),
            }
        })
        .build(ui.k)
        .key("confirm-delete");
    Dialog::new("confirm", title)
        .description(body)
        .width(420.0)
        .fit()
        .body_padded(true)
        .open(true)
        .on_close(close)
        .child(footer(ui, submit))
        .build(ui.k, layer);
}

fn connect(ui: &Ui, layer: &mut Vec<El>) {
    let step = |n: usize, title: &str, body: String| {
        row()
            .w_full()
            .gap(12.0)
            .items_start()
            .child(
                row()
                    .size(24.0, 24.0)
                    .radius(12.0)
                    .center()
                    .fill(ui.accent_soft())
                    .child(
                        text(n.to_string())
                            .font(ui.k.ty.small_medium)
                            .color(ui.accent()),
                    ),
            )
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .gap(3.0)
                    .child(
                        text(title.to_string())
                            .font(ui.k.ty.ui_medium)
                            .color(ui.k.c.text_strong),
                    )
                    .child(
                        text(body)
                            .font(ui.k.ty.small)
                            .color(ui.k.c.text_muted)
                            .wrap(),
                    ),
            )
    };
    let port = match &ui.s.server {
        crate::state::Server::Listening(p) => p.to_string(),
        _ => ui.s.port.text.clone(),
    };
    let body = col()
        .w_full()
        .gap(16.0)
        .child(step(
            1,
            "Load the extension",
            "chrome://extensions → Developer mode → Load unpacked".into(),
        ))
        .child(step(2, "Pair it", format!("Paste the token. Port {port}")))
        .child(step(3, "Record", "Steps appear here as you click".into()))
        .child(
            row().gap(8.0).child(
                Button::new("Copy pairing token")
                    .variant(ButtonVariant::Outline)
                    .icon(&rune_kit::glyphs::COPY)
                    .on_press(|s: &mut App, tx: &mut rune::Tx| {
                        tx.copy(s.token.clone());
                        s.notify("Token copied", None);
                    })
                    .build(ui.k)
                    .key("connect-copy"),
            ),
        );
    Dialog::new("connect", "Record in your browser")
        .width(460.0)
        .fit()
        .body_padded(true)
        .open(true)
        .on_close(close)
        .child(body)
        .build(ui.k, layer);
}

pub fn permission_row(ui: &Ui, p: Permission, granted: bool) -> El {
    let (title, why) = match p {
        Permission::Accessibility => ("Accessibility", "Notices clicks and what you clicked"),
        Permission::ScreenRecording => ("Screen Recording", "A screenshot for each step"),
    };
    let status: El = if granted {
        Badge::new("Allowed")
            .variant(BadgeVariant::Success)
            .build(ui.k)
    } else {
        Button::new("Allow…")
            .variant(ButtonVariant::Outline)
            .control_size(rune_kit::ControlSize::Small)
            .on_press(move |s: &mut App| s.allow(p))
            .build(ui.k)
            .key(format!("allow-{p:?}"))
    };
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(common::icon_tile(
            ui,
            &theme::SHIELD,
            if granted {
                ui.k.c.success.icon
            } else {
                ui.k.c.warning.icon
            },
            32.0,
        ))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(3.0)
                .child(
                    text(title)
                        .font(ui.k.ty.ui_medium)
                        .color(ui.k.c.text_strong),
                )
                .child(
                    text(why)
                        .font(ui.k.ty.small)
                        .color(ui.k.c.text_muted)
                        .wrap(),
                ),
        )
        .child(status)
}

fn permissions(ui: &Ui, layer: &mut Vec<El>) {
    let p = ui.s.permissions;
    let body = col()
        .w_full()
        .gap(16.0)
        .child(permission_row(
            ui,
            Permission::Accessibility,
            p.accessibility,
        ))
        .child(permission_row(
            ui,
            Permission::ScreenRecording,
            p.screen_recording,
        ));
    let start = Button::new("Start recording")
        .variant(ButtonVariant::Submit)
        .icon(&theme::RECORD)
        .disabled(!p.all())
        .on_press(|s: &mut App, tx: &mut Tx| s.start_recording(tx))
        .build(ui.k)
        .key("permissions-start");
    Dialog::new("permissions", "Allow OpenScribe to record")
        .description("Only while recording. Passwords are never read.")
        .width(520.0)
        .fit()
        .body_padded(true)
        .open(true)
        .on_close(close)
        .child(body)
        .footer(footer(ui, start))
        .build(ui.k, layer);
}

pub fn view(ui: &Ui, layer: &mut Vec<El>) {
    match &ui.s.modal {
        None => {}
        Some(Modal::Report(r)) => report(ui, r, layer),
        Some(Modal::NewSop(n)) => new_sop(ui, n, layer),
        Some(Modal::AddGuides {
            sop,
            section,
            picked,
        }) => add_guides(ui, sop, section, picked, layer),
        Some(Modal::Confirm(c)) => confirm(ui, c, layer),
        Some(Modal::Connect) => connect(ui, layer),
        Some(Modal::Permissions) => permissions(ui, layer),
        Some(Modal::Shortcuts) => shortcuts(ui, layer),
    }
}

pub fn keycaps(ui: &Ui, keys: &[&str]) -> El {
    keys.iter().fold(row().gap(4.0).center_y(), |r, k| {
        r.child(
            row()
                .h(24.0)
                .min_w(24.0)
                .px(7.0)
                .center()
                .radius(6.0)
                .fill(ui.k.c.layer_02)
                .border(1.0, ui.k.c.border_strong)
                .child(
                    text(k.to_string())
                        .font(ui.k.ty.small_medium)
                        .color(ui.k.c.text_base),
                ),
        )
    })
}

fn shortcuts(ui: &Ui, layer: &mut Vec<El>) {
    let group = |scope: crate::keys::Scope, title: &str, blurb: &str| {
        let mut list = col()
            .w_full()
            .radius(ui.k.radius.md)
            .border(1.0, ui.line())
            .clip_rounded(ui.k.radius.md);
        for (i, sc) in crate::keys::ALL
            .iter()
            .filter(|x| x.scope == scope)
            .enumerate()
        {
            let mut r = row()
                .w_full()
                .gap(12.0)
                .center_y()
                .px(14.0)
                .py(9.0)
                .child(
                    text(sc.what)
                        .font(ui.k.ty.ui)
                        .color(ui.k.c.text_base)
                        .grow(1.0)
                        .shrink(),
                )
                .child(keycaps(ui, sc.keys));
            if i > 0 {
                r = r.border_sides([1.0, 0.0, 0.0, 0.0], ui.line());
            }
            list = list.child(r);
        }
        col()
            .w_full()
            .gap(8.0)
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text(title.to_string())
                            .font(ui.k.ty.ui_medium)
                            .color(ui.k.c.text_strong),
                    )
                    .child(
                        text(blurb.to_string())
                            .font(ui.k.ty.small)
                            .color(ui.k.c.text_muted),
                    ),
            )
            .child(list)
    };
    let body = col()
        .w_full()
        .gap(18.0)
        .child(group(crate::keys::Scope::Anywhere, "Anywhere", "any app"))
        .child(group(crate::keys::Scope::InApp, "In OpenScribe", ""));
    Dialog::new("shortcuts", "Keyboard shortcuts")
        .width(500.0)
        .fit()
        .body_padded(true)
        .open(true)
        .on_close(close)
        .child(body)
        .build(ui.k, layer);
}
