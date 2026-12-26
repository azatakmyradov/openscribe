use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use krilla::Document;
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{Path, PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use parley::fontique::Blob;
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, GlyphRun, Layout,
    LayoutContext, LineHeight, OverflowWrap, PositionedLayoutItem, StyleProperty,
};

use super::{Block, Doc, Result, Run, callout, fit_png, markup, text_lines};
use crate::describe::plain;
use crate::model::StepKind;

const INTER: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");

const PAGE_W: f32 = 595.28;
const PAGE_H: f32 = 841.89;
const LEFT: f32 = 56.0;
const WIDTH: f32 = PAGE_W - 2.0 * LEFT;
const TOP: f32 = 56.0;
const BOTTOM: f32 = PAGE_H - 64.0;
const STEP_INDENT: f32 = 28.0;
const SHOT_GAP: f32 = 10.0;
const PT_PER_PX: f32 = 72.0 / 96.0;
const KAPPA: f32 = 0.552_284_8;
const MIN_SHOT_H: f32 = 160.0;
const FIT_SLACK: f32 = 0.5;

type Color = [u8; 3];
const FG: Color = [24, 24, 27];
const MUTED: Color = [113, 113, 122];
const LINE: Color = [228, 228, 231];
const CARD: Color = [250, 250, 250];
const ACCENT: Color = [79, 70, 229];
const WHITE: Color = [255, 255, 255];
const TIP: (Color, Color) = ([236, 253, 245], [4, 120, 87]);
const ALERT: (Color, Color) = ([255, 247, 237], [194, 65, 12]);

#[derive(Clone, Copy)]
struct Style {
    size: f32,
    weight: f32,
    color: Color,
    line: f32,
}

const fn style(size: f32, weight: f32, color: Color) -> Style {
    Style {
        size,
        weight,
        color,
        line: 1.45,
    }
}

const TITLE: Style = Style {
    line: 1.2,
    ..style(22.0, 600.0, FG)
};
const SUBTITLE: Style = style(10.5, 400.0, MUTED);
const H2: Style = Style {
    line: 1.25,
    ..style(15.0, 600.0, FG)
};
const H3: Style = Style {
    line: 1.3,
    ..style(12.0, 600.0, FG)
};
const BODY: Style = style(10.5, 400.0, FG);
const CELL: Style = style(9.5, 400.0, FG);
const CELL_KEY: Style = style(9.5, 400.0, MUTED);
const CELL_HEAD: Style = style(9.5, 600.0, FG);
const FOOTER: Style = style(8.5, 400.0, MUTED);
const NUMBER: Style = Style {
    line: 1.0,
    ..style(9.0, 600.0, WHITE)
};

struct Para {
    layout: Layout<Color>,
    text: String,
}

impl Para {
    fn height(&self) -> f32 {
        self.layout.height()
    }

    fn line_box(&self, i: usize) -> (f32, f32) {
        let m = self.layout.get(i).map(|l| *l.metrics()).unwrap_or_default();
        (m.block_min_coord, m.block_max_coord)
    }
}

fn printable(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\t' => Some(' '),
            '\n' => Some(c),
            c if c.is_control() || c == '\u{FFFE}' || c == '\u{FFFF}' => None,
            c => Some(c),
        })
        .collect()
}

struct Typesetter {
    fonts: FontContext,
    layouts: LayoutContext<Color>,
}

thread_local! {
    static TYPESETTER: RefCell<Option<Typesetter>> = const { RefCell::new(None) };
}

impl Typesetter {
    fn new() -> Self {
        let mut fonts = FontContext::new();
        for data in [INTER, INTER_SEMIBOLD] {
            fonts
                .collection
                .register_fonts(Blob::new(Arc::new(data)), None);
        }
        Self {
            fonts,
            layouts: LayoutContext::new(),
        }
    }

    fn para(&mut self, runs: &[Run], style: Style, width: f32) -> Rc<Para> {
        let runs: Vec<(String, bool)> = runs.iter().map(|r| (printable(r.text), r.bold)).collect();
        let text: String = runs.iter().map(|r| r.0.as_str()).collect();
        let mut b = self
            .layouts
            .ranged_builder(&mut self.fonts, &text, 1.0, false);
        b.push_default(StyleProperty::FontFamily(FontFamily::from(
            "Inter, emoji, \"Segoe UI Symbol\", \"Apple Symbols\", \"Noto Sans Symbols 2\", \"Cambria Math\", \"Noto Sans Math\"",
        )));
        b.push_default(StyleProperty::FontSize(style.size));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            style.line,
        )));
        b.push_default(StyleProperty::Brush(style.color));
        b.push_default(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
        let mut at = 0;
        for (t, bold) in &runs {
            if *bold {
                b.push(
                    StyleProperty::FontWeight(FontWeight::new(600.0)),
                    at..at + t.len(),
                );
            }
            at += t.len();
        }
        for (j, vs) in text.match_indices('\u{FE0F}') {
            let start = text[..j].char_indices().next_back().map_or(j, |(i, _)| i);
            b.push(
                StyleProperty::FontFamily(FontFamily::from("emoji, Inter")),
                start..j + vs.len(),
            );
        }
        let mut layout = b.build(&text);
        layout.break_all_lines(Some(width));
        layout.align(Alignment::Start, AlignmentOptions::default());
        Rc::new(Para { layout, text })
    }

    fn plain(&mut self, text: &str, style: Style, width: f32) -> Rc<Para> {
        self.para(&[Run { text, bold: false }], style, width)
    }

    fn marked(&mut self, text: &str, mut style: Style, width: f32, prefix: &str) -> Rc<Para> {
        let mut m = markup(text);
        if m.emphasis && style.color == FG {
            style.color = MUTED;
        }
        if !prefix.is_empty() {
            m.runs.insert(
                0,
                Run {
                    text: prefix,
                    bold: true,
                },
            );
        }
        self.para(&m.runs, style, width)
    }
}

enum Op {
    Text {
        para: Rc<Para>,
        lines: Range<usize>,
        x: f32,
        layout_y: f32,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Option<Color>,
        stroke: Option<Color>,
    },
    Image {
        image: Image,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
}

struct Heading {
    level: u8,
    title: String,
    page: usize,
    y: f32,
}

struct Pager {
    pages: Vec<Vec<Op>>,
    y: f32,
    headings: Vec<Heading>,
}

impl Pager {
    fn new() -> Self {
        Self {
            pages: vec![Vec::new()],
            y: TOP,
            headings: Vec::new(),
        }
    }

    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.y = TOP;
    }

    fn room(&self) -> f32 {
        BOTTOM - self.y
    }

    fn at_top(&self) -> bool {
        self.y <= TOP + 0.5
    }

    fn break_unless_fits(&mut self, h: f32) {
        if h > self.room() + FIT_SLACK && !self.at_top() {
            self.new_page();
        }
    }

    fn space_unless_top(&mut self, h: f32) {
        if !self.at_top() {
            self.y = (self.y + h).min(BOTTOM);
        }
    }

    fn push(&mut self, op: Op) {
        self.pages.last_mut().expect("a page").push(op);
    }

    fn text(&mut self, para: &Rc<Para>, x: f32) {
        let n = para.layout.len();
        let mut start = 0;
        while start < n {
            let top = para.line_box(start).0;
            let mut end = start;
            while end < n && para.line_box(end).1 - top <= self.room() + FIT_SLACK {
                end += 1;
            }
            if end == start {
                if !self.at_top() {
                    self.new_page();
                    continue;
                }
                end = start + 1;
            }
            self.push(Op::Text {
                para: para.clone(),
                lines: start..end,
                x,
                layout_y: self.y - top,
            });
            self.y += para.line_box(end - 1).1 - top;
            start = end;
            if start < n {
                self.new_page();
            }
        }
    }

    fn text_at(&mut self, para: &Rc<Para>, x: f32, y: f32) {
        self.push(Op::Text {
            para: para.clone(),
            lines: 0..para.layout.len(),
            x,
            layout_y: y,
        });
    }

    fn rect(
        &mut self,
        (x, y, w, h): (f32, f32, f32, f32),
        radius: f32,
        fill: Option<Color>,
        stroke: Option<Color>,
    ) {
        self.push(Op::Rect {
            x,
            y,
            w,
            h,
            radius,
            fill,
            stroke,
        });
    }

    fn heading(&mut self, level: u8, title: &str) {
        self.headings.push(Heading {
            level,
            title: title.to_string(),
            page: self.pages.len() - 1,
            y: self.y,
        });
    }
}

struct Column {
    width: f32,
    key: bool,
}

const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 6.0;
const HEAD_GAP: f32 = 18.0;
const SUB_GAP: f32 = 8.0;
const HEAD_PAD: f32 = 10.0;
const CALLOUT_PAD: f32 = 8.0;

fn fits(h: f32, above: f32) -> bool {
    h <= BOTTOM - TOP - above + FIT_SLACK
}

struct Table {
    cols: Vec<Column>,
    head: Option<Vec<String>>,
    rows: Vec<Vec<String>>,
}

fn table_of(b: &Block) -> Option<Table> {
    let col = |width, key| Column { width, key };
    match b {
        Block::Meta(rows) => Some(Table {
            cols: vec![col(130.0, true), col(WIDTH - 130.0, false)],
            head: None,
            rows: rows
                .iter()
                .map(|(k, v)| vec![k.to_string(), v.clone()])
                .collect(),
        }),
        Block::Revisions(rows) => Some(Table {
            cols: vec![
                col(70.0, false),
                col(90.0, false),
                col(WIDTH - 160.0, false),
            ],
            head: Some(vec!["Version".into(), "Date".into(), "Change".into()]),
            rows: rows
                .iter()
                .map(|(v, d, n)| vec![v.clone(), d.clone(), n.clone()])
                .collect(),
        }),
        _ => None,
    }
}

impl Table {
    fn row(&self, t: &mut Typesetter, cells: &[String], header: bool) -> (Vec<Rc<Para>>, f32) {
        let paras: Vec<Rc<Para>> = self
            .cols
            .iter()
            .zip(cells)
            .map(|(c, text)| {
                let style = match (header, c.key) {
                    (true, _) => CELL_HEAD,
                    (false, true) => CELL_KEY,
                    (false, false) => CELL,
                };
                t.plain(text, style, c.width - 2.0 * PAD_X)
            })
            .collect();
        let h = paras.iter().map(|p| p.height()).fold(0.0, f32::max) + 2.0 * PAD_Y;
        (paras, h)
    }

    fn head(&self, t: &mut Typesetter) -> Option<(Vec<Rc<Para>>, f32)> {
        self.head.as_ref().map(|cells| self.row(t, cells, true))
    }

    fn keep(&self, t: &mut Typesetter, above: f32) -> f32 {
        let head_h = self.head(t).map_or(0.0, |h| h.1);
        let Some(cells) = self.rows.first() else {
            return head_h;
        };
        let (paras, h) = self.row(t, cells, false);
        let line = paras.iter().map(|p| p.line_box(0).1).fold(0.0, f32::max) + 2.0 * PAD_Y;
        head_h + h.min((BOTTOM - TOP - above - head_h).max(line))
    }

    fn draw(&self, t: &mut Typesetter, p: &mut Pager, above: f32) {
        let head = self.head(t);
        let head_h = head.as_ref().map_or(0.0, |h| h.1);
        let draw_head = |p: &mut Pager| {
            if let Some((paras, h)) = &head {
                let mut x = LEFT;
                for (c, para) in self.cols.iter().zip(paras) {
                    p.rect((x, p.y, c.width, *h), 0.0, Some(CARD), Some(LINE));
                    p.text_at(para, x + PAD_X, p.y + PAD_Y);
                    x += c.width;
                }
                p.y += h;
            }
        };
        p.break_unless_fits(self.keep(t, above));
        draw_head(p);
        for (i, cells) in self.rows.iter().enumerate() {
            let (paras, h) = self.row(t, cells, false);
            if i > 0 {
                let page = p.pages.len();
                p.break_unless_fits(h.min(BOTTOM - TOP - head_h));
                if p.pages.len() != page {
                    draw_head(p);
                }
            }
            let mut starts = vec![0; paras.len()];
            let mut fresh = false;
            loop {
                let room = p.room() - 2.0 * PAD_Y + FIT_SLACK;
                let force = fresh || p.at_top();
                let seg: Vec<(usize, usize, f32)> = paras
                    .iter()
                    .zip(&starts)
                    .map(|(para, &start)| {
                        let n = para.layout.len();
                        let top = para.line_box(start).0;
                        let mut end = start;
                        while end < n && para.line_box(end).1 - top <= room {
                            end += 1;
                        }
                        if end == start && start < n && force {
                            end += 1;
                        }
                        (start, end, top)
                    })
                    .collect();
                let done = paras
                    .iter()
                    .zip(&seg)
                    .all(|(para, s)| s.1 >= para.layout.len());
                if !done && seg.iter().all(|(s, e, _)| s == e) {
                    p.new_page();
                    draw_head(p);
                    fresh = true;
                    continue;
                }
                let h = paras
                    .iter()
                    .zip(&seg)
                    .filter(|(_, (s, e, _))| e > s)
                    .map(|(para, (_, e, top))| para.line_box(e - 1).1 - top)
                    .fold(0.0, f32::max)
                    + 2.0 * PAD_Y;
                let mut x = LEFT;
                for ((c, para), &(start, end, top)) in self.cols.iter().zip(&paras).zip(&seg) {
                    p.rect((x, p.y, c.width, h), 0.0, None, Some(LINE));
                    if end > start {
                        p.push(Op::Text {
                            para: para.clone(),
                            lines: start..end,
                            x: x + PAD_X,
                            layout_y: p.y + PAD_Y - top,
                        });
                    }
                    x += c.width;
                }
                p.y += h;
                if done {
                    break;
                }
                starts = seg.iter().map(|s| s.1).collect();
                p.new_page();
                draw_head(p);
                fresh = true;
            }
        }
    }
}

fn shot_size(png: &[u8], above: f32) -> Result<(f32, f32)> {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(png))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let mut iw = (WIDTH - STEP_INDENT).min(w * PT_PER_PX);
    let mut ih = iw * h / w;
    let max = match BOTTOM - TOP - above - SHOT_GAP {
        m if m < MIN_SHOT_H => BOTTOM - TOP,
        m => m,
    };
    if ih > max {
        iw *= max / ih;
        ih = max;
    }
    Ok((iw, ih))
}

struct HeadingPlan {
    para: Rc<Para>,
    gap: f32,
    height: f32,
}

fn heading_plan(t: &mut Typesetter, b: &Block) -> Option<HeadingPlan> {
    match b {
        Block::Heading(h) => {
            let para = t.plain(h, H2, WIDTH);
            Some(HeadingPlan {
                height: para.height() + 2.0 * HEAD_PAD,
                para,
                gap: HEAD_GAP,
            })
        }
        Block::Step {
            kind: StepKind::Heading,
            text,
            ..
        } => {
            let para = t.marked(text, H3, WIDTH, "");
            Some(HeadingPlan {
                height: para.height() + HEAD_PAD,
                para,
                gap: SUB_GAP,
            })
        }
        _ => None,
    }
}

struct StepPlan {
    para: Rc<Para>,
    shot: Option<(f32, f32)>,
    keep: f32,
}

fn step_plan(t: &mut Typesetter, text: &str, image: Option<&[u8]>, above: f32) -> Result<StepPlan> {
    let para = t.marked(text, BODY, WIDTH - STEP_INDENT, "");
    let shot = image
        .map(|png| shot_size(png, above + para.height()))
        .transpose()?;
    let full = para.height() + shot.map_or(0.0, |s| SHOT_GAP + s.1);
    let keep = [full, para.height()]
        .into_iter()
        .find(|h| fits(*h, above))
        .unwrap_or(para.line_box(0).1);
    Ok(StepPlan { para, shot, keep })
}

struct CalloutPlan {
    para: Rc<Para>,
    bg: Color,
    boxed: bool,
    keep: f32,
}

fn callout_plan(
    t: &mut Typesetter,
    kind: StepKind,
    label: &str,
    text: &str,
    above: f32,
) -> CalloutPlan {
    let (bg, fg) = if kind == StepKind::Tip { TIP } else { ALERT };
    let style = Style { color: fg, ..BODY };
    let para = t.marked(text, style, WIDTH - 24.0, &format!("{label}: "));
    let h = para.height() + 2.0 * CALLOUT_PAD;
    let boxed = fits(h, above);
    let keep = if boxed { h } else { para.line_box(0).1 };
    CalloutPlan {
        para,
        bg,
        boxed,
        keep,
    }
}

fn text_line(t: &mut Typesetter, line: &super::Line) -> (Rc<Para>, f32) {
    if line.bullet {
        (t.marked(line.text, BODY, WIDTH - 14.0, ""), LEFT + 14.0)
    } else {
        (t.marked(line.text, BODY, WIDTH, ""), LEFT)
    }
}

fn keep(t: &mut Typesetter, blocks: &[Block], mut i: usize, mut above: f32) -> Result<f32> {
    let mut headings = 0.0;
    while let Some(h) = blocks.get(i).and_then(|b| heading_plan(t, b)) {
        let gap = blocks
            .get(i + 1)
            .and_then(|n| heading_plan(t, n))
            .map_or(0.0, |n| n.gap);
        headings += h.height + gap;
        above += h.height + gap;
        i += 1;
        if headings > BOTTOM - TOP {
            return Ok(headings);
        }
    }
    let Some(b) = blocks.get(i) else {
        return Ok(headings);
    };
    Ok(headings
        + match b {
            Block::Step {
                kind, text, image, ..
            } => match callout(*kind) {
                Some((_, label)) => callout_plan(t, *kind, label, text, above).keep,
                None => step_plan(t, text, image.as_deref(), above)?.keep,
            },
            Block::Text(text) => text_lines(text)
                .next()
                .map_or(0.0, |line| text_line(t, &line).0.line_box(0).1),
            b => table_of(b).map_or(0.0, |tbl| tbl.keep(t, above)),
        })
}

fn step(
    t: &mut Typesetter,
    p: &mut Pager,
    number: Option<usize>,
    plan: StepPlan,
    image: Option<&[u8]>,
) -> Result<()> {
    let StepPlan { para, shot, keep } = plan;
    p.break_unless_fits(keep);
    if let Some(n) = number {
        let (top, bottom) = para.line_box(0);
        let cy = p.y + (top + bottom) / 2.0;
        let r = 10.0;
        p.rect((LEFT, cy - r, 2.0 * r, 2.0 * r), r, Some(ACCENT), None);
        let mut num = t.plain(&n.to_string(), NUMBER, WIDTH);
        let fit = 2.0 * r - 4.0;
        if num.layout.width() > fit {
            let size = NUMBER.size * fit / num.layout.width();
            num = t.plain(&n.to_string(), Style { size, ..NUMBER }, WIDTH);
        }
        let (nw, nh) = (num.layout.width(), num.height());
        p.text_at(&num, LEFT + r - nw / 2.0, cy - nh / 2.0);
    }
    p.text(&para, LEFT + STEP_INDENT);
    if let (Some((w, h)), Some(png)) = (shot, image) {
        let (png, _, _) = fit_png(png)?;
        let image = Image::from_png(png.into(), true)?;
        p.y += SHOT_GAP;
        p.break_unless_fits(h);
        let (x, y) = (LEFT + STEP_INDENT, p.y);
        p.push(Op::Image { image, x, y, w, h });
        p.rect((x, y, w, h), 6.0, None, Some(LINE));
        p.y += h;
    }
    p.y += 18.0;
    Ok(())
}

fn layout(t: &mut Typesetter, doc: &Doc) -> Result<Pager> {
    let mut p = Pager::new();
    let title = t.plain(&doc.title, TITLE, WIDTH);
    p.text(&title, LEFT);
    p.y += 4.0;
    let sub = t.plain(&doc.subtitle, SUBTITLE, WIDTH);
    p.text(&sub, LEFT);
    p.y += 22.0;
    let mut above = p.y - TOP;
    let mut flowing = false;
    for (i, b) in doc.blocks.iter().enumerate() {
        let mut next_above = 0.0;
        if let Some(h) = heading_plan(t, b) {
            p.space_unless_top(h.gap);
            if i == 0 {
                above = p.y - TOP;
            }
            let next = doc.blocks.get(i + 1).and_then(|n| heading_plan(t, n));
            let k = keep(t, &doc.blocks, i, above)?;
            let whole = next.is_none() || (!flowing && fits(k, above));
            flowing = !whole && next.is_some();
            let page = p.pages.len();
            p.break_unless_fits(if whole { k } else { h.height });
            if p.pages.len() != page {
                above = 0.0;
            }
            if let Block::Heading(title) = b {
                if !p.at_top() {
                    p.rect((LEFT, p.y, WIDTH, 0.0), 0.0, None, Some(LINE));
                }
                p.y += HEAD_PAD;
                p.heading(0, title);
            } else if let Block::Step { text, .. } = b {
                p.heading(1, &plain(text));
            }
            let before = p.pages.len();
            p.text(&h.para, LEFT);
            p.y += HEAD_PAD;
            let gap = next.map_or(0.0, |n| n.gap);
            next_above = if !whole {
                0.0
            } else if p.pages.len() != before {
                p.y - TOP + gap
            } else {
                above + h.height + gap
            };
        } else {
            match b {
                Block::Text(text) => {
                    for line in text_lines(text) {
                        let (para, x) = text_line(t, &line);
                        p.break_unless_fits(para.line_box(0).1);
                        if line.bullet {
                            let dot = t.plain("•", BODY, 14.0);
                            let y = p.y;
                            p.text_at(&dot, LEFT + 3.0, y);
                        }
                        p.text(&para, x);
                        p.y += 5.0;
                    }
                    p.y += 6.0;
                }
                Block::Step {
                    number,
                    kind,
                    text,
                    image,
                } => match callout(*kind) {
                    Some((_, label)) => {
                        let c = callout_plan(t, *kind, label, text, above);
                        p.break_unless_fits(c.keep);
                        if c.boxed {
                            let h = c.para.height() + 2.0 * CALLOUT_PAD;
                            p.rect((LEFT, p.y, WIDTH, h), 6.0, Some(c.bg), None);
                            p.text_at(&c.para, LEFT + 12.0, p.y + CALLOUT_PAD);
                            p.y += h;
                        } else {
                            p.text(&c.para, LEFT);
                        }
                        p.y += 14.0;
                    }
                    None => {
                        let plan = step_plan(t, text, image.as_deref(), above)?;
                        step(t, &mut p, *number, plan, image.as_deref())?;
                    }
                },
                b => {
                    if let Some(tbl) = table_of(b) {
                        tbl.draw(t, &mut p, above);
                        if matches!(b, Block::Meta(_)) {
                            p.y += 8.0;
                        }
                    }
                }
            }
        }
        above = next_above;
    }
    let total = p.pages.len();
    let made = t.plain("Made with OpenScribe", FOOTER, WIDTH);
    for i in 0..total {
        let page_no = t.plain(&format!("Page {} of {total}", i + 1), FOOTER, WIDTH);
        let y = PAGE_H - 40.0;
        let ops = &mut p.pages[i];
        ops.push(Op::Text {
            lines: 0..made.layout.len(),
            para: made.clone(),
            x: LEFT,
            layout_y: y,
        });
        ops.push(Op::Text {
            lines: 0..page_no.layout.len(),
            x: LEFT + WIDTH - page_no.layout.width(),
            para: page_no,
            layout_y: y,
        });
    }
    Ok(p)
}

fn rgb(c: Color) -> rgb::Color {
    rgb::Color::new(c[0], c[1], c[2])
}

fn fill(c: Color) -> Fill {
    Fill {
        paint: rgb(c).into(),
        ..Fill::default()
    }
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let mut b = PathBuilder::new();
    let r = r.min(w / 2.0).min(h / 2.0);
    if r <= 0.0 {
        if h <= 0.0 {
            b.move_to(x, y);
            b.line_to(x + w, y);
        } else {
            b.push_rect(Rect::from_xywh(x, y, w, h)?);
        }
        return b.finish();
    }
    let k = r * KAPPA;
    let (x1, y1) = (x + w, y + h);
    b.move_to(x + r, y);
    b.line_to(x1 - r, y);
    b.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    b.line_to(x1, y1 - r);
    b.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    b.line_to(x + r, y1);
    b.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    b.close();
    b.finish()
}

type FontKey = (u64, u32, Vec<([u8; 4], u32)>);

#[derive(Default)]
struct Fonts(HashMap<FontKey, Option<Font>>);

impl Fonts {
    fn get(&mut self, run: &parley::Run<Color>) -> Option<Font> {
        let f = run.font();
        let synthesis = run.synthesis();
        let vars: Vec<([u8; 4], f32)> = synthesis
            .variation_settings()
            .iter()
            .map(|(tag, v)| (tag.to_be_bytes(), *v))
            .collect();
        let key = (
            f.data.id(),
            f.index,
            vars.iter().map(|(t, v)| (*t, v.to_bits())).collect(),
        );
        self.0
            .entry(key)
            .or_insert_with(|| {
                let (data, _) = f.data.clone().into_raw_parts();
                if vars.is_empty() {
                    Font::new(data.into(), f.index)
                } else {
                    let coords: Vec<(Tag, f32)> =
                        vars.iter().map(|(t, v)| (Tag::new(t), *v)).collect();
                    Font::new_variable(data.into(), f.index, &coords)
                }
            })
            .clone()
    }
}

fn glyph_run_glyphs(gr: &GlyphRun<Color>, clusters: &[parley::Cluster<Color>]) -> Vec<KrillaGlyph> {
    let size = gr.run().font_size();
    let rtl = gr.run().is_rtl();
    let mut glyphs = Vec::new();
    for (n, c) in clusters.iter().enumerate() {
        let mut range = c.text_range();
        let neighbours: Box<dyn Iterator<Item = &parley::Cluster<Color>>> = if rtl {
            Box::new(clusters[..n].iter().rev())
        } else {
            Box::new(clusters[n + 1..].iter())
        };
        for other in neighbours.take_while(|o| o.is_ligature_continuation()) {
            let r = other.text_range();
            range = range.start.min(r.start)..range.end.max(r.end);
        }
        for g in c.glyphs() {
            glyphs.push(KrillaGlyph::new(
                GlyphId::new(g.id),
                g.advance / size,
                g.x / size,
                -g.y / size,
                0.0,
                range.clone(),
                None,
            ));
        }
    }
    glyphs
}

fn draw_text(s: &mut Surface, fonts: &mut Fonts, para: &Para, lines: Range<usize>, x: f32, y: f32) {
    for i in lines {
        let Some(line) = para.layout.get(i) else {
            continue;
        };
        let mut run_clusters = (usize::MAX, Vec::new(), 0);
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(gr) = item else {
                continue;
            };
            let run = gr.run();
            if run_clusters.0 != run.index() {
                run_clusters = (run.index(), run.visual_clusters().collect(), 0);
            }
            let (_, clusters, next) = &mut run_clusters;
            let want = gr.glyphs().count();
            let start = *next;
            let mut have = 0;
            while let Some(c) = clusters.get(*next)
                && (have < want || (!run.is_rtl() && c.is_ligature_continuation()))
            {
                have += c.glyphs().count();
                *next += 1;
            }
            let Some(font) = fonts.get(run) else {
                continue;
            };
            let glyphs = glyph_run_glyphs(&gr, &clusters[start..*next]);
            if glyphs.is_empty() {
                continue;
            }
            s.set_fill(Some(fill(gr.style().brush)));
            s.draw_glyphs(
                Point::from_xy(x + gr.offset(), y + gr.baseline()),
                &glyphs,
                font,
                &para.text,
                run.font_size(),
                false,
            );
        }
    }
}

fn draw(s: &mut Surface, fonts: &mut Fonts, op: Op) {
    match op {
        Op::Text {
            para,
            lines,
            x,
            layout_y,
        } => draw_text(s, fonts, &para, lines, x, layout_y),
        Op::Rect {
            x,
            y,
            w,
            h,
            radius,
            fill: f,
            stroke,
        } => {
            let Some(path) = rounded(x, y, w, h, radius) else {
                return;
            };
            s.set_fill(f.map(fill));
            s.set_stroke(stroke.map(|c| Stroke {
                paint: rgb(c).into(),
                width: 0.75,
                ..Stroke::default()
            }));
            s.draw_path(&path);
            s.set_stroke(None);
        }
        Op::Image { image, x, y, w, h } => {
            let (Some(clip), Some(size)) = (rounded(x, y, w, h, 6.0), Size::from_wh(w, h)) else {
                return;
            };
            s.push_clip_path(&clip, &FillRule::NonZero);
            s.push_transform(&Transform::from_translate(x, y));
            s.draw_image(image, size);
            s.pop();
            s.pop();
        }
    }
}

fn outline(headings: &[Heading]) -> Outline {
    let node = |h: &Heading| {
        OutlineNode::new(
            h.title.clone(),
            XyzDestination::new(h.page, Point::from_xy(LEFT, (h.y - 12.0).max(0.0))),
        )
    };
    let mut top: Vec<OutlineNode> = Vec::new();
    let mut nested = false;
    for h in headings {
        match top.last_mut() {
            Some(parent) if h.level > 0 && nested => parent.push_child(node(h)),
            _ => {
                nested = h.level == 0;
                top.push(node(h));
            }
        }
    }
    let mut o = Outline::new();
    for n in top {
        o.push_child(n);
    }
    o
}

pub(super) fn render(doc: &Doc) -> Result<Vec<u8>> {
    let pager =
        TYPESETTER.with_borrow_mut(|t| layout(t.get_or_insert_with(Typesetter::new), doc))?;
    let mut fonts = Fonts::default();
    let mut pdf = Document::new();
    let settings = PageSettings::from_wh(PAGE_W, PAGE_H).ok_or("bad page size")?;
    for ops in pager.pages {
        let mut page = pdf.start_page_with(settings.clone());
        let mut s = page.surface();
        for op in ops {
            draw(&mut s, &mut fonts, op);
        }
        s.finish();
        page.finish();
    }
    pdf.set_outline(outline(&pager.headings));
    pdf.set_metadata(
        Metadata::new()
            .title(printable(&doc.title))
            .creator("OpenScribe".into()),
    );
    pdf.finish()
        .map_err(|e| format!("couldn't write the PDF: {e:?}"))
}
