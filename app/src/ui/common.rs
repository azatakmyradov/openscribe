use openscribe_core::describe;
use openscribe_core::model::{SopStatus, Step};
use rune::{
    Align, Color, El, Icon, ScrollSpec, Span, SurfaceFit, TextStyle, Tx, col, el, icon, rich, row,
    text,
};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, ScrollBar, Switch,
    Toast, ToastRegion,
};

use crate::state::App;
use crate::theme;

pub struct Ui<'a> {
    pub s: &'a App,
    pub k: &'a Kit,
    pub dark: bool,
}

pub const EDGE: f32 = 16.0;
pub const RAIL: f32 = 32.0;
pub const ROW_PX: f32 = RAIL - EDGE;
pub const HEADER_H: f32 = 52.0;
pub const SECTION_GAP: f32 = 24.0;
pub const LABEL_GAP: f32 = 8.0;
pub const ROW_H: f32 = 48.0;
pub const ROW_H_DESCRIBED: f32 = 60.0;
pub const CONTENT_W: f32 = 860.0;

impl Ui<'_> {
    pub fn h1(&self) -> TextStyle {
        TextStyle {
            size: 22.0,
            weight: 600.0,
            line_height: 28.0,
            tracking: -0.3,
            ..self.k.ty.body_medium
        }
    }
    pub fn h2(&self) -> TextStyle {
        TextStyle {
            size: 15.0,
            weight: 600.0,
            line_height: 22.0,
            ..self.k.ty.body_medium
        }
    }
    pub fn title(&self) -> TextStyle {
        self.k.ty.body_medium
    }
    pub fn step(&self) -> TextStyle {
        self.k.ty.body
    }
    pub fn description(&self) -> TextStyle {
        TextStyle {
            size: 12.0,
            line_height: 16.0,
            ..self.k.ty.ui
        }
    }
    pub fn accent(&self) -> Color {
        theme::accent(self.dark)
    }
    pub fn accent_soft(&self) -> Color {
        theme::accent_soft(self.dark)
    }
    pub fn card_fill(&self) -> Color {
        self.k.c.bg_base
    }
    pub fn line(&self) -> Color {
        self.k.c.border_muted
    }
    pub fn hair(&self) -> f32 {
        1.0
    }
}

pub struct Page {
    pub back: bool,
    pub title: String,
    pub actions: Vec<El>,
    pub body: El,
}

pub fn pane(ui: &Ui, key: &str, title: &str, back: bool, actions: Vec<El>, body: El) -> Page {
    let body = col()
        .key("pane-body")
        .w_full()
        .px(EDGE)
        .pt(4.0)
        .pb(40.0)
        .child(body.w_full())
        .scroll(ScrollSpec::default())
        .scroll_bar(ui.k)
        .grow(1.0)
        .min_h(0.0);
    Page {
        back,
        title: title.to_string(),
        actions,
        body: col()
            .key(format!("page-{key}"))
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(body),
    }
}

impl Page {
    /// The back arrow, if any, then the title.
    pub fn lead(&self, ui: &Ui) -> Vec<El> {
        let mut lead = Vec::new();
        if self.back {
            lead.push(
                IconButton::new(&theme::BACK)
                    .variant(IconButtonVariant::GhostMuted)
                    .control_size(ControlSize::Small)
                    .label("Back")
                    .help(if cfg!(target_os = "macos") {
                        "Back (⌘[)"
                    } else {
                        "Back (Alt+←)"
                    })
                    .on_press(|s: &mut App| s.back())
                    .build(ui.k)
                    .key("pane-back"),
            );
        }
        lead.push(
            text(self.title.clone())
                .key("pane-title")
                .role("heading")
                .level(1)
                .font(ui.title())
                .color(ui.k.c.text_base)
                .shrink()
                .truncate(),
        );
        lead
    }

    /// The page with its header drawn at its top.
    pub fn with_header(self, ui: &Ui) -> El {
        let head = row()
            .key("pane-header")
            .w_full()
            .h(HEADER_H)
            .pl(if self.back { EDGE - 4.0 } else { RAIL })
            .pr(EDGE)
            .gap(8.0)
            .center_y()
            .children(self.lead(ui))
            .child(el().key("pane-spacer").grow(1.0))
            .children(self.actions);
        col()
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(head)
            .child(self.body)
    }
}

pub fn stack() -> El {
    col().w_full().gap(SECTION_GAP)
}

pub fn section(ui: &Ui, key: &str, label: &str, rows: Vec<El>) -> El {
    section_with(ui, key, label, None, rows)
}

pub fn section_with(ui: &Ui, key: &str, label: &str, accessory: Option<El>, rows: Vec<El>) -> El {
    let mut head = row()
        .key("section-label")
        .w_full()
        .h(20.0)
        .px(ROW_PX)
        .gap(8.0)
        .center_y()
        .child(section_label(ui, label).grow(1.0));
    if let Some(a) = accessory {
        head = head.child(a);
    }
    col()
        .key(key.to_string())
        .w_full()
        .gap(LABEL_GAP)
        .child(head)
        .child(card(ui, "card", rows))
}

pub fn section_label(ui: &Ui, label: &str) -> El {
    text(label.to_string())
        .font(ui.k.ty.ui_medium)
        .color(ui.k.c.text_muted)
}

pub fn card(ui: &Ui, key: &str, rows: Vec<El>) -> El {
    let mut c = raised(ui, key);
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            c = c.child(
                el().key(format!("sep{i}"))
                    .h(ui.hair())
                    .mx(ROW_PX)
                    .fill(ui.line())
                    .a11y_hidden(),
            );
        }
        c = c.child(r);
    }
    c
}

pub fn raised(ui: &Ui, key: &str) -> El {
    let mut c = col()
        .key(key.to_string())
        .w_full()
        .fill(ui.k.c.bg_base)
        .radius(ui.k.radius.lg)
        .border(1.0, ui.k.c.border_weak);
    for s in &ui.k.elevation.raised {
        c = c.box_shadow(*s);
    }
    c
}

pub fn setting(ui: &Ui, key: &str, title: &str, description: Option<&str>, control: El) -> El {
    item(
        ui,
        key,
        None,
        title,
        description.map(str::to_string),
        Some(control),
    )
}

pub fn item(
    ui: &Ui,
    key: &str,
    lead: Option<El>,
    title: &str,
    description: Option<String>,
    control: Option<El>,
) -> El {
    let mut words = col().grow(1.0).shrink().min_w(0.0).gap(2.0).child(
        text(title.to_string())
            .key("title")
            .font(ui.k.ty.ui)
            .color(ui.k.c.text_base)
            .wrap(),
    );
    let described = description.is_some();
    if let Some(d) = description {
        words = words.child(
            text(d)
                .key("description")
                .font(ui.description())
                .color(ui.k.c.text_muted)
                .wrap(),
        );
    }
    let mut r = row()
        .key(key.to_string())
        .w_full()
        .min_h(if described { ROW_H_DESCRIBED } else { ROW_H })
        .px(ROW_PX)
        .py(8.0)
        .gap(12.0)
        .center_y();
    if let Some(l) = lead {
        r = r.child(l);
    }
    r = r.child(words);
    if let Some(c) = control {
        r = r.child(c);
    }
    r
}

pub fn toggle(
    ui: &Ui,
    key: &str,
    title: &str,
    description: &str,
    on: bool,
    flip: fn(&mut App),
) -> El {
    let switch = Switch::new(on)
        .label(title)
        .hide_label()
        .standard()
        .on_toggle(flip)
        .build(ui.k)
        .key("switch");
    setting(ui, key, title, Some(description), switch)
}

pub fn link_row(
    ui: &Ui,
    key: &str,
    title: &str,
    description: Option<&str>,
    f: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    item(
        ui,
        key,
        None,
        title,
        description.map(str::to_string),
        Some(icon(&rune_kit::glyphs::CHEVRON_RIGHT, 14.0).color(ui.k.c.icon_faint)),
    )
    .hover(ui.k.c.surface_hover)
    .radius(ui.k.radius.lg)
    .cursor(rune::Cursor::Pointer)
    .role("button")
    .label(title.to_string())
    .focusable(true)
    .on_press(f)
}

pub fn empty(ui: &Ui, i: &'static Icon, heading: &str, body: &str, action: Option<El>) -> El {
    let mut c = col()
        .key("empty")
        .w_full()
        .items_center()
        .gap(6.0)
        .pt(72.0)
        .pb(40.0)
        .child(
            row()
                .size(40.0, 40.0)
                .radius(ui.k.radius.lg)
                .center()
                .fill(ui.k.c.layer_02)
                .child(icon(i, 18.0).color(ui.k.c.icon_muted))
                .mb(8.0),
        )
        .child(
            text(heading.to_string())
                .font(ui.title())
                .color(ui.k.c.text_base),
        )
        .child(
            text(body.to_string())
                .font(ui.description())
                .color(ui.k.c.text_muted)
                .wrap()
                .align(Align::Center)
                .max_w(300.0),
        );
    if let Some(a) = action {
        c = c.child(row().mt(12.0).child(a));
    }
    c
}

pub fn status(ui: &Ui, dot: Color, label: impl Into<String>) -> El {
    row()
        .gap(6.0)
        .center_y()
        .child(el().size(7.0, 7.0).radius(3.5).fill(dot))
        .child(text(label.into()).font(ui.k.ty.ui).color(ui.k.c.text_muted))
}

pub fn ico(ui: &Ui, i: &'static Icon, size: f32, c: Color) -> El {
    let _ = ui;
    icon(i, size).color(c)
}

pub fn icon_tile(ui: &Ui, i: &'static Icon, tint: Color, size: f32) -> El {
    row()
        .size(size, size)
        .radius(size * 0.28)
        .center()
        .fill(tint.alpha(if ui.dark { 0.2 } else { 0.12 }))
        .child(icon(i, size * 0.5).color(tint))
}

pub fn step_text(ui: &Ui, t: &str, style: TextStyle, color: Color) -> El {
    let mut content = String::new();
    let mut spans = Vec::new();
    for (piece, bold) in describe::spans(t) {
        let start = content.len();
        content.push_str(piece);
        if bold {
            spans.push(
                Span::new(start, content.len())
                    .weight(600.0)
                    .color(ui.k.c.text_strong),
            );
        }
    }
    if content.is_empty() {
        return text("Empty step").font(style).color(ui.k.c.text_faint);
    }
    rich(content, spans).font(style).color(color).wrap()
}

pub fn thumb(ui: &Ui, cover: Option<&Step>, w: f32, h: f32) -> El {
    let frame = el()
        .size(w, h)
        .radius(ui.k.radius.md)
        .clip_rounded(ui.k.radius.md)
        .fill(ui.k.c.layer_02);
    let empty = |frame: El| {
        frame
            .center()
            .child(icon(&theme::GUIDE, 18.0).color(ui.k.c.icon_faint))
    };
    let Some(step) = cover else {
        return empty(frame);
    };
    let Some((px, size)) = step.image.as_ref().and_then(|name| ui.s.pixels(name)) else {
        return empty(frame);
    };
    let mut frame = frame.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fill));
    if step.redactions.is_empty() {
        return frame;
    }
    let Some([iw, ih]) = size.filter(|[iw, ih]| *iw > 0 && *ih > 0) else {
        return empty(el().size(w, h).radius(ui.k.radius.md).fill(ui.k.c.layer_02));
    };
    let scale = (w / iw as f32).max(h / ih as f32);
    let (dw, dh) = (iw as f32 * scale, ih as f32 * scale);
    let (ox, oy) = ((w - dw) / 2.0, (h - dh) / 2.0);
    for r in &step.redactions {
        frame = frame.child(
            el().absolute(ox + r.x * dw, oy + r.y * dh)
                .size((r.w * dw).max(1.0), (r.h * dh).max(1.0))
                .fill(rune::oklch(0.44, 0.012, 286.0))
                .a11y_hidden(),
        );
    }
    frame
}

pub fn status_tag(ui: &Ui, sop: SopStatus) -> El {
    let dot = match sop {
        SopStatus::Draft => ui.k.c.icon_faint,
        SopStatus::InReview => ui.k.c.warning.icon,
        SopStatus::Approved => ui.k.c.success.icon,
        SopStatus::Archived => ui.k.c.border_strong,
    };
    status(ui, dot, sop.label())
}

pub fn ghost_icon(ui: &Ui, i: &'static Icon, label: &str, f: impl Fn(&mut App) + 'static) -> El {
    IconButton::new(i)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label(label)
        .help(label)
        .on_press(f)
        .build(ui.k)
}

pub fn primary(
    ui: &Ui,
    label: &str,
    i: Option<&'static Icon>,
    f: impl Fn(&mut App) + 'static,
) -> El {
    let mut b = Button::new(label)
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Small);
    if let Some(i) = i {
        b = b.icon(i);
    }
    b.on_press(f).build(ui.k)
}

pub fn secondary(
    ui: &Ui,
    label: &str,
    i: Option<&'static Icon>,
    f: impl Fn(&mut App) + 'static,
) -> El {
    let mut b = Button::new(label)
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small);
    if let Some(i) = i {
        b = b.icon(i);
    }
    b.on_press(f).build(ui.k)
}

pub fn ghost(ui: &Ui, label: &str, i: Option<&'static Icon>, f: impl Fn(&mut App) + 'static) -> El {
    let mut b = Button::new(label)
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small);
    if let Some(i) = i {
        b = b.icon(i);
    }
    b.on_press(f).build(ui.k)
}

pub fn notice(ui: &Ui) -> Option<El> {
    let n = ui.s.notice.as_ref()?;
    let mut t = Toast::new("notice", n.title.clone())
        .width(340.0)
        .on_close(|s: &mut App| s.notice = None)
        .closable();
    if let Some(d) = &n.detail {
        t = t.description(d.clone());
    }
    t = t.icon(
        ui.k,
        if n.error {
            &theme::ALERT
        } else {
            &rune_kit::glyphs::CIRCLE_CHECK
        },
    );
    if let Some(path) = n.path.clone() {
        let reveal = path.clone();
        t = t.action(ui.k, "Open", true, move |s: &mut App, tx: &mut Tx| {
            if let Err(e) = tx.open_path(&path) {
                s.fail("Couldn't open the export", e.to_string());
            }
        });
        t = t.action(
            ui.k,
            "Show in folder",
            false,
            move |s: &mut App, tx: &mut Tx| {
                if let Err(e) = tx.reveal_path(&reveal) {
                    s.fail("Couldn't show the export", e.to_string());
                }
            },
        );
    }
    Some(
        ToastRegion::new()
            .pin(None, None, Some(16.0), Some(16.0))
            .toast(t.build(ui.k))
            .build(ui.k),
    )
}

pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
