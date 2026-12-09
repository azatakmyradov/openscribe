use openscribe_core::describe;
use openscribe_core::model::{FeedbackKind, SopStatus, Step};
use rune::{Align, Color, El, Icon, ScrollSpec, Span, SurfaceFit, TextStyle, Tx, col, el, icon, rich, row, text};
use rune_kit::{ScrollBar, Badge, BadgeVariant, Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, Toast, ToastRegion};

use crate::state::{App, Screen};
use crate::theme;

pub struct Ui<'a> {
    pub s: &'a App,
    pub k: &'a Kit,
    pub dark: bool,
}

impl Ui<'_> {
    pub fn h1(&self) -> TextStyle {
        TextStyle { size: 26.0, weight: 650.0, line_height: 32.0, tracking: -0.4, ..self.k.ty.body_medium }
    }
    pub fn h2(&self) -> TextStyle {
        TextStyle { size: 17.0, weight: 620.0, line_height: 22.0, tracking: -0.15, ..self.k.ty.body_medium }
    }
    pub fn lead(&self) -> TextStyle {
        TextStyle { size: 15.0, line_height: 22.0, ..self.k.ty.body }
    }
    pub fn step(&self) -> TextStyle {
        TextStyle { size: 15.0, line_height: 22.0, ..self.k.ty.body }
    }
    pub fn eyebrow(&self) -> TextStyle {
        TextStyle { size: 11.5, weight: 600.0, tracking: 0.6, ..self.k.ty.small_medium }
    }
    pub fn accent(&self) -> Color {
        theme::accent(self.dark)
    }
    pub fn accent_soft(&self) -> Color {
        theme::accent_soft(self.dark)
    }
    pub fn card_fill(&self) -> Color {
        self.k.c.layer_01
    }
    pub fn line(&self) -> Color {
        self.k.c.border_weak
    }
}

pub const CONTENT_W: f32 = 760.0;

pub fn page(ui: &Ui, key: &str, title: El, subtitle: Option<El>, actions: Option<El>, body: El) -> El {
    let mut head_text = col().gap(6.0).w_full().shrink().child(title);
    if let Some(sub) = subtitle {
        head_text = head_text.child(sub);
    }
    let mut header = row().w_full().gap(16.0).items_start().child(head_text);
    if let Some(a) = actions {
        header = header.child(a);
    }
    let column = col().w_full().max_w(CONTENT_W).gap(28.0).child(header).child(body);
    col()
        .key(format!("page-{key}"))
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(
            col()
                .w_full()
                .items_center()
                .px(32.0)
                .pt(28.0)
                .pb(72.0)
                .child(column)
                .scroll(ScrollSpec::default())
                .scroll_bar(ui.k)
                .grow(1.0)
                .min_h(0.0),
        )
}

pub fn title(ui: &Ui, t: impl Into<String>) -> El {
    text(t.into()).font(ui.h1()).color(ui.k.c.text_strong).wrap()
}

pub fn subtitle(ui: &Ui, t: impl Into<String>) -> El {
    text(t.into()).font(ui.lead()).color(ui.k.c.text_muted).wrap()
}

pub fn eyebrow(ui: &Ui, t: &str) -> El {
    text(t.to_uppercase()).font(ui.eyebrow()).color(ui.k.c.text_faint)
}

pub fn section_head(ui: &Ui, t: &str, trailing: Option<El>) -> El {
    let mut r = row().w_full().center_y().justify_between().child(text(t.to_string()).font(ui.h2()).color(ui.k.c.text_strong));
    if let Some(e) = trailing {
        r = r.child(e);
    }
    r
}

pub fn ico(ui: &Ui, i: &'static Icon, size: f32, c: Color) -> El {
    let _ = ui;
    icon(i, size).color(c)
}

pub fn icon_tile(ui: &Ui, i: &'static Icon, tint: Color, size: f32) -> El {
    row().size(size, size).radius(size * 0.28).center().fill(tint.alpha(if ui.dark { 0.2 } else { 0.12 })).child(icon(i, size * 0.5).color(tint))
}

pub fn empty(ui: &Ui, i: &'static Icon, heading: &str, body: &str, action: Option<El>) -> El {
    let mut c = col()
        .w_full()
        .items_center()
        .gap(10.0)
        .py(48.0)
        .px(24.0)
        .radius(ui.k.radius.lg)
        .border(1.0, ui.line())
        .fill(ui.card_fill())
        .child(icon_tile(ui, i, ui.accent(), 44.0))
        .child(text(heading.to_string()).font(ui.h2()).color(ui.k.c.text_strong).mt(6.0))
        .child(text(body.to_string()).font(ui.k.ty.body).color(ui.k.c.text_muted).wrap().align(Align::Center).max_w(420.0));
    if let Some(a) = action {
        c = c.child(row().mt(8.0).child(a));
    }
    c
}

pub fn step_text(ui: &Ui, t: &str, style: TextStyle, color: Color) -> El {
    let mut content = String::new();
    let mut spans = Vec::new();
    for (piece, bold) in describe::spans(t) {
        let start = content.len();
        content.push_str(piece);
        if bold {
            spans.push(Span::new(start, content.len()).weight(650.0).color(ui.k.c.text_strong));
        }
    }
    if content.is_empty() {
        return text("Empty step — click to write it").font(style).color(ui.k.c.text_faint);
    }
    rich(content, spans).font(style).color(color).wrap()
}

pub fn thumb(ui: &Ui, cover: Option<&Step>, w: f32, h: f32) -> El {
    let frame = el().size(w, h).radius(ui.k.radius.md).clip_rounded(ui.k.radius.md).fill(ui.k.c.layer_02).border(1.0, ui.line());
    let empty = |frame: El| frame.center().child(icon(&theme::GUIDE, 20.0).color(ui.k.c.icon_faint));
    let Some(step) = cover else { return empty(frame) };
    let Some((px, size)) = step.image.as_ref().and_then(|name| ui.s.pixels(name)) else { return empty(frame) };
    let mut frame = frame.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fill));
    if step.redactions.is_empty() {
        return frame;
    }
    let Some([iw, ih]) = size.filter(|[iw, ih]| *iw > 0 && *ih > 0) else { return empty(el().size(w, h).radius(ui.k.radius.md).fill(ui.k.c.layer_02).border(1.0, ui.line())) };
    let scale = (w / iw as f32).max(h / ih as f32);
    let (dw, dh) = (iw as f32 * scale, ih as f32 * scale);
    let (ox, oy) = ((w - dw) / 2.0, (h - dh) / 2.0);
    for r in &step.redactions {
        frame = frame.child(el().absolute(ox + r.x * dw, oy + r.y * dh).size((r.w * dw).max(1.0), (r.h * dh).max(1.0)).fill(rune::oklch(0.44, 0.012, 286.0)).a11y_hidden());
    }
    frame
}

pub fn status_badge(ui: &Ui, status: SopStatus) -> El {
    let v = match status {
        SopStatus::Draft => BadgeVariant::Subtle,
        SopStatus::InReview => BadgeVariant::Warning,
        SopStatus::Approved => BadgeVariant::Success,
        SopStatus::Archived => BadgeVariant::Neutral,
    };
    Badge::new(status.label()).variant(v).build(ui.k)
}

pub fn ghost_icon(ui: &Ui, i: &'static Icon, label: &str, f: impl Fn(&mut App) + 'static) -> El {
    IconButton::new(i).variant(IconButtonVariant::GhostMuted).control_size(ControlSize::Small).label(label).help(label).on_press(f).build(ui.k)
}

pub fn primary(ui: &Ui, label: &str, i: Option<&'static Icon>, f: impl Fn(&mut App) + 'static) -> El {
    let mut b = Button::new(label).variant(ButtonVariant::Submit);
    if let Some(i) = i {
        b = b.icon(i);
    }
    b.on_press(f).build(ui.k)
}

pub fn secondary(ui: &Ui, label: &str, i: Option<&'static Icon>, f: impl Fn(&mut App) + 'static) -> El {
    let mut b = Button::new(label).variant(ButtonVariant::Outline);
    if let Some(i) = i {
        b = b.icon(i);
    }
    b.on_press(f).build(ui.k)
}

pub fn ghost(ui: &Ui, label: &str, i: Option<&'static Icon>, f: impl Fn(&mut App) + 'static) -> El {
    let mut b = Button::new(label).variant(ButtonVariant::Ghost);
    if let Some(i) = i {
        b = b.icon(i);
    }
    b.on_press(f).build(ui.k)
}

pub fn toolbar_actions(ui: &Ui) -> El {
    let mut r = row().gap(4.0).center_y();
    if matches!(ui.s.screen, Screen::Guide(_) | Screen::Sop(_)) {
        r = r.child(
            Button::new("Back")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .icon(&theme::BACK)
                .on_press(|s: &mut App| s.back())
                .build(ui.k)
                .key("toolbar-back"),
        );
    }
    r.child(
        Button::new("Report an issue")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .icon(&theme::BUG)
            .help(format!("Tell us about a bug or idea ({})", crate::REPORT_SHORTCUT))
            .on_press(|s: &mut App| s.open_report(FeedbackKind::Bug))
            .build(ui.k)
            .key("toolbar-report"),
    )
}

pub fn notice(ui: &Ui) -> Option<El> {
    let n = ui.s.notice.as_ref()?;
    let mut t = Toast::new("notice", n.title.clone()).width(360.0).on_close(|s: &mut App| s.notice = None).closable();
    if let Some(d) = &n.detail {
        t = t.description(d.clone());
    }
    t = t.icon(ui.k, if n.error { &theme::ALERT } else { &rune_kit::glyphs::CIRCLE_CHECK });
    if let Some(path) = n.path.clone() {
        let reveal = path.clone();
        t = t.action(ui.k, "Open", true, move |s: &mut App, tx: &mut Tx| {
            if let Err(e) = tx.open_path(&path) {
                s.fail("Couldn't open the export", e.to_string());
            }
        });
        t = t.action(ui.k, "Show in folder", false, move |s: &mut App, tx: &mut Tx| {
            if let Err(e) = tx.reveal_path(&reveal) {
                s.fail("Couldn't show the export", e.to_string());
            }
        });
    }
    Some(ToastRegion::new().pin(None, None, Some(20.0), Some(20.0)).toast(t.build(ui.k)).build(ui.k))
}

pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
