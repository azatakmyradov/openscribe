use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use image::{ImageFormat, Rgba, RgbaImage};

use crate::describe::plain;
use crate::model::{Guide, Library, SectionBody, Sop, Step, StepKind, date};

mod docx;
mod pdf;

pub type Result<T> = std::result::Result<T, String>;

enum Block {
    Meta(Vec<(&'static str, String)>),
    Heading(String),
    Text(String),
    Step {
        number: Option<usize>,
        kind: StepKind,
        text: String,
        image: Option<Vec<u8>>,
    },
    Revisions(Vec<(String, String, String)>),
}

struct Doc {
    base: String,
    title: String,
    subtitle: String,
    blocks: Vec<Block>,
}

const ACCENT: Rgba<u8> = Rgba([79, 70, 229, 255]);
const REDACTED: Rgba<u8> = Rgba([82, 82, 91, 255]);

/// The screenshot as it should leave the app: redactions covered, the clicked
/// element outlined and the click ringed.
pub fn render_step_image(media: &Path, step: &Step) -> Result<Option<Vec<u8>>> {
    let Some(name) = step.image.as_deref() else {
        return Ok(None);
    };
    let bytes = std::fs::read(media.join(name)).map_err(|e| format!("{name}: {e}"))?;
    let mut img = image::load_from_memory(&bytes)
        .map_err(|e| format!("{name}: {e}"))?
        .to_rgba8();
    for r in &step.redactions {
        cover(&mut img, *r);
    }
    if let Some(t) = step.target.filter(|t| !t.is_empty()) {
        outline(&mut img, t);
    }
    if let Some((x, y)) = step.click {
        ring(&mut img, x, y);
    }
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(Some(out.into_inner()))
}

fn px(img: &RgbaImage, r: crate::model::Rect) -> (u32, u32, u32, u32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let r = r.clamped();
    let x0 = (r.x * w).floor() as u32;
    let y0 = (r.y * h).floor() as u32;
    let x1 = (((r.x + r.w) * w).ceil() as u32).min(img.width());
    let y1 = (((r.y + r.h) * h).ceil() as u32).min(img.height());
    (x0, y0, x1, y1)
}

pub(crate) fn cover(img: &mut RgbaImage, r: crate::model::Rect) {
    let (x0, y0, x1, y1) = px(img, r);
    for y in y0..y1 {
        for x in x0..x1 {
            img.put_pixel(x, y, REDACTED);
        }
    }
}

fn blend(img: &mut RgbaImage, x: i64, y: i64, c: Rgba<u8>, a: f32) {
    if x < 0 || y < 0 || x >= i64::from(img.width()) || y >= i64::from(img.height()) {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    for i in 0..3 {
        p.0[i] = (f32::from(p.0[i]) * (1.0 - a) + f32::from(c.0[i]) * a).round() as u8;
    }
}

fn outline(img: &mut RgbaImage, r: crate::model::Rect) {
    let (x0, y0, x1, y1) = px(img, r);
    let t = (img.width().max(img.height()) / 400).max(2);
    for y in y0.saturating_sub(t)..(y1 + t).min(img.height()) {
        for x in x0.saturating_sub(t)..(x1 + t).min(img.width()) {
            let inside = x >= x0 && x < x1 && y >= y0 && y < y1;
            if !inside {
                blend(img, i64::from(x), i64::from(y), ACCENT, 0.9);
            }
        }
    }
}

fn ring(img: &mut RgbaImage, fx: f32, fy: f32) {
    let (cx, cy) = (fx * img.width() as f32, fy * img.height() as f32);
    let radius = (img.width().max(img.height()) as f32 / 60.0).max(12.0);
    let width = (radius / 4.0).max(3.0);
    let reach = (radius + width) as i64 + 2;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            let edge = (width / 2.0 - (d - radius).abs() + 0.5).clamp(0.0, 1.0);
            let fill = if d < radius { 0.18 } else { 0.0 };
            let a = edge.max(fill);
            if a > 0.0 {
                blend(img, cx as i64 + dx, cy as i64 + dy, ACCENT, a);
            }
        }
    }
}

fn guide_blocks(g: &Guide, media: &Path, blocks: &mut Vec<Block>) -> Result<()> {
    for (i, step) in g.steps.iter().enumerate() {
        blocks.push(Block::Step {
            number: g.step_number(i),
            kind: step.kind,
            text: step.text.clone(),
            image: render_step_image(media, step)?,
        });
    }
    Ok(())
}

fn guide_doc(g: &Guide, media: &Path) -> Result<Doc> {
    let mut blocks = Vec::new();
    if !g.description.trim().is_empty() {
        blocks.push(Block::Text(g.description.clone()));
    }
    guide_blocks(g, media, &mut blocks)?;
    let subtitle = format!("{} steps · updated {}", g.action_count(), date(g.updated));
    Ok(Doc {
        base: slug(&g.title),
        title: g.title.clone(),
        subtitle,
        blocks,
    })
}

fn sop_doc(lib: &Library, sop: &Sop, media: &Path) -> Result<Doc> {
    let mut meta = vec![
        ("Status", sop.status.label().to_string()),
        ("Version", sop.version.clone()),
    ];
    for (k, v) in [
        ("Document ID", &sop.code),
        ("Owner", &sop.owner),
        ("Department", &sop.department),
    ] {
        if !v.trim().is_empty() {
            meta.push((k, v.clone()));
        }
    }
    meta.push(("Last updated", date(sop.updated)));
    if let Some(t) = sop.next_review() {
        meta.push(("Next review", date(t)));
    }
    let mut blocks = vec![Block::Meta(meta)];
    for section in &sop.sections {
        blocks.push(Block::Heading(section.title.clone()));
        match &section.body {
            SectionBody::Text(t) if t.trim().is_empty() => {}
            SectionBody::Text(t) => blocks.push(Block::Text(t.clone())),
            SectionBody::Guides(ids) => {
                let guides: Vec<&Guide> = ids.iter().filter_map(|id| lib.guide(id)).collect();
                if guides.is_empty() {
                    blocks.push(Block::Text("_No guides added yet._".into()));
                }
                for (n, g) in guides.iter().enumerate() {
                    if guides.len() > 1 {
                        blocks.push(Block::Step {
                            number: None,
                            kind: StepKind::Heading,
                            text: format!("Part {}: {}", n + 1, g.title),
                            image: None,
                        });
                    }
                    guide_blocks(g, media, &mut blocks)?;
                }
            }
        }
    }
    blocks.push(Block::Heading("Revision history".into()));
    blocks.push(Block::Revisions(
        sop.revisions
            .iter()
            .map(|r| (r.version.clone(), date(r.date), r.note.clone()))
            .collect(),
    ));
    let subtitle = if sop.code.trim().is_empty() {
        "Standard operating procedure".into()
    } else {
        format!("Standard operating procedure · {}", sop.code)
    };
    Ok(Doc {
        base: format!("{}-sop", slug(&sop.title)),
        title: sop.title.clone(),
        subtitle,
        blocks,
    })
}

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out
        .trim_end_matches('-')
        .chars()
        .take(60)
        .collect::<String>();
    if out.is_empty() {
        "untitled".into()
    } else {
        out
    }
}

fn callout(kind: StepKind) -> Option<(&'static str, &'static str)> {
    match kind {
        StepKind::Tip => Some(("TIP", "Tip")),
        StepKind::Alert => Some(("WARNING", "Important")),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Run<'a> {
    text: &'a str,
    bold: bool,
}

#[derive(Debug, PartialEq)]
struct Markup<'a> {
    runs: Vec<Run<'a>>,
    emphasis: bool,
}

fn markup(s: &str) -> Markup<'_> {
    let t = s.trim();
    let (s, emphasis) = match t.strip_prefix('_').and_then(|t| t.strip_suffix('_')) {
        Some(inner) if !inner.is_empty() => (inner, true),
        _ => (s, false),
    };
    let runs = s
        .split("**")
        .enumerate()
        .filter(|(_, part)| !part.is_empty())
        .map(|(i, text)| Run {
            text,
            bold: i % 2 == 1,
        })
        .collect();
    Markup { runs, emphasis }
}

#[derive(Debug, PartialEq)]
struct Line<'a> {
    bullet: bool,
    text: &'a str,
}

fn text_lines(t: &str) -> impl Iterator<Item = Line<'_>> {
    t.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| {
        match l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            Some(text) => Line { bullet: true, text },
            None => Line {
                bullet: false,
                text: l,
            },
        }
    })
}

const PRINT_MAX_PX: u32 = 1600;

fn fit_png(png: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    let (w, h) = image::ImageReader::new(Cursor::new(png))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    let long = w.max(h);
    if long <= PRINT_MAX_PX {
        return Ok((png.to_vec(), w, h));
    }
    let scale =
        |n: u32| ((f64::from(n) * f64::from(PRINT_MAX_PX) / f64::from(long)).round() as u32).max(1);
    let (nw, nh) = (scale(w), scale(h));
    let img = image::load_from_memory(png)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let small = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
    let mut out = Cursor::new(Vec::new());
    small
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((out.into_inner(), nw, nh))
}

fn md_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\`*_[]<>#!|~&".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn md_text(s: &str) -> String {
    s.split("**").map(md_literal).collect::<Vec<_>>().join("**")
}

fn to_markdown(doc: &Doc, image_dir: &str, images: &mut Vec<(String, Vec<u8>)>) -> String {
    let mut md = format!(
        "# {}\n\n_{}_\n",
        md_literal(&doc.title),
        md_literal(&doc.subtitle)
    );
    for b in &doc.blocks {
        md.push('\n');
        match b {
            Block::Meta(rows) => {
                md.push_str("| | |\n|---|---|\n");
                for (k, v) in rows {
                    md.push_str(&format!("| **{k}** | {} |\n", md_literal(v)));
                }
            }
            Block::Heading(h) => md.push_str(&format!("## {}\n", md_literal(h))),
            Block::Text(t) => md.push_str(&format!("{}\n", md_text(t))),
            Block::Step {
                kind: StepKind::Heading,
                text,
                ..
            } => md.push_str(&format!("### {}\n", md_literal(&plain(text)))),
            Block::Step {
                number,
                kind,
                text,
                image,
            } => {
                let text = &md_text(text);
                match (callout(*kind), number) {
                    (Some((tag, _)), _) => md.push_str(&format!("> [!{tag}]\n> {text}\n")),
                    (None, Some(n)) => md.push_str(&format!("**{n}.** {text}\n")),
                    (None, None) => md.push_str(&format!("{text}\n")),
                }
                if let Some(bytes) = image {
                    let name = format!("step-{:03}.png", images.len() + 1);
                    md.push_str(&format!(
                        "\n![{}]({image_dir}/{name})\n",
                        plain(text).replace(['[', ']', '\\'], "")
                    ));
                    images.push((name, bytes.clone()));
                }
            }
            Block::Revisions(rows) => {
                md.push_str("| Version | Date | Change |\n|---|---|---|\n");
                for (v, d, n) in rows {
                    md.push_str(&format!(
                        "| {} | {d} | {} |\n",
                        md_literal(v),
                        md_literal(n)
                    ));
                }
            }
        }
    }
    md
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn inline(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in esc(s).split("**").enumerate() {
        if i % 2 == 1 {
            out.push_str(&format!("<strong>{part}</strong>"))
        } else {
            out.push_str(part)
        }
    }
    let t = out.trim();
    if t.len() > 2 && t.starts_with('_') && t.ends_with('_') {
        format!("<em>{}</em>", &t[1..t.len() - 1])
    } else {
        out
    }
}

fn text_html(t: &str) -> String {
    let mut html = String::new();
    let mut list = false;
    for line in t.lines() {
        let l = line.trim();
        if let Some(item) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            if !list {
                html.push_str("<ul>");
                list = true;
            }
            html.push_str(&format!("<li>{}</li>", inline(item)));
            continue;
        }
        if list {
            html.push_str("</ul>");
            list = false;
        }
        if !l.is_empty() {
            html.push_str(&format!("<p>{}</p>", inline(l)));
        }
    }
    if list {
        html.push_str("</ul>");
    }
    html
}

const CSS: &str = "
:root{--bg:#fff;--fg:#18181b;--muted:#71717a;--line:#e4e4e7;--card:#fafafa;--accent:#4f46e5;--tip:#ecfdf5;--tipfg:#047857;--alert:#fff7ed;--alertfg:#c2410c}
@media (prefers-color-scheme:dark){:root{--bg:#0b0b0e;--fg:#f4f4f5;--muted:#a1a1aa;--line:#27272a;--card:#131316;--tip:#052e1f;--tipfg:#6ee7b7;--alert:#2a1606;--alertfg:#fdba74}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.6 Inter,ui-sans-serif,system-ui,sans-serif}
main{max-width:820px;margin:0 auto;padding:56px 20px 96px}h1{font-size:34px;line-height:1.2;margin:0 0 6px;letter-spacing:-.02em}
.sub{color:var(--muted);margin:0 0 32px}h2{font-size:21px;margin:40px 0 12px;padding-top:8px;border-top:1px solid var(--line)}
h3{font-size:17px;margin:28px 0 8px}.step{display:grid;grid-template-columns:32px 1fr;gap:14px;margin:18px 0 26px}
.num{width:28px;height:28px;border-radius:14px;background:var(--accent);color:#fff;font-weight:600;font-size:14px;display:flex;align-items:center;justify-content:center;margin-top:1px}
.step img{display:block;width:100%;margin-top:12px;border:1px solid var(--line);border-radius:10px}
.callout{border-radius:10px;padding:12px 16px;margin:16px 0}.tip{background:var(--tip);color:var(--tipfg)}.alert{background:var(--alert);color:var(--alertfg)}
table{border-collapse:collapse;width:100%;font-size:14px}td,th{border:1px solid var(--line);padding:8px 10px;text-align:left}th{background:var(--card)}
.meta td:first-child{color:var(--muted);width:180px}footer{margin-top:64px;color:var(--muted);font-size:13px}
@media print{main{padding:0}.step{break-inside:avoid}}
";

fn to_html(doc: &Doc) -> String {
    let mut h = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{0}</title><style>{CSS}</style></head><body><main><h1>{0}</h1><p class=\"sub\">{1}</p>",
        esc(&doc.title),
        esc(&doc.subtitle)
    );
    for b in &doc.blocks {
        match b {
            Block::Meta(rows) => {
                h.push_str("<table class=\"meta\">");
                for (k, v) in rows {
                    h.push_str(&format!("<tr><td>{k}</td><td>{}</td></tr>", esc(v)));
                }
                h.push_str("</table>");
            }
            Block::Heading(t) => h.push_str(&format!("<h2>{}</h2>", esc(t))),
            Block::Text(t) => h.push_str(&text_html(t)),
            Block::Step {
                kind: StepKind::Heading,
                text,
                ..
            } => h.push_str(&format!("<h3>{}</h3>", inline(text))),
            Block::Step {
                number,
                kind,
                text,
                image,
            } => {
                let img = image.as_ref().map(|b| {
                    let data = base64::engine::general_purpose::STANDARD.encode(b);
                    format!(
                        "<img alt=\"{}\" src=\"data:image/png;base64,{data}\">",
                        esc(&plain(text))
                    )
                });
                match (callout(*kind), number) {
                    (Some((_, label)), _) => {
                        let class = if *kind == StepKind::Tip {
                            "tip"
                        } else {
                            "alert"
                        };
                        h.push_str(&format!(
                            "<div class=\"callout {class}\"><strong>{label}:</strong> {}</div>",
                            inline(text)
                        ));
                    }
                    (None, n) => h.push_str(&format!(
                        "<div class=\"step\"><div class=\"num\">{}</div><div>{}{}</div></div>",
                        n.map_or(String::new(), |n| n.to_string()),
                        inline(text),
                        img.unwrap_or_default()
                    )),
                }
            }
            Block::Revisions(rows) => {
                h.push_str("<table><tr><th>Version</th><th>Date</th><th>Change</th></tr>");
                for (v, d, n) in rows {
                    h.push_str(&format!(
                        "<tr><td>{}</td><td>{d}</td><td>{}</td></tr>",
                        esc(v),
                        esc(n)
                    ));
                }
                h.push_str("</table>");
            }
        }
    }
    h.push_str("<footer>Made with OpenScribe</footer></main></body></html>");
    h
}

fn reserve(
    out_dir: &Path,
    base: &str,
    ext: &str,
    with_images: bool,
) -> Result<(String, std::fs::File)> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    for n in 1..1000 {
        let name = if n == 1 {
            base.to_string()
        } else {
            format!("{base}-{n}")
        };
        let path = out_dir.join(format!("{name}.{ext}"));
        let file = match std::fs::File::create_new(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        if with_images {
            match std::fs::create_dir(out_dir.join(format!("{name}-images"))) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        return Ok((name, file));
    }
    Err(format!("no free name for {base}.{ext}"))
}

fn write_markdown(doc: &Doc, out_dir: &Path) -> Result<PathBuf> {
    let mut images = Vec::new();
    let has_images = doc
        .blocks
        .iter()
        .any(|b| matches!(b, Block::Step { image: Some(_), .. }));
    let (base, mut file) = reserve(out_dir, &doc.base, "md", has_images)?;
    let image_dir = format!("{base}-images");
    let md = to_markdown(doc, &image_dir, &mut images);
    for (name, bytes) in images {
        std::fs::write(out_dir.join(&image_dir).join(name), bytes).map_err(|e| e.to_string())?;
    }
    file.write_all(md.as_bytes()).map_err(|e| e.to_string())?;
    Ok(out_dir.join(format!("{base}.md")))
}

fn write_html(doc: &Doc, out_dir: &Path) -> Result<PathBuf> {
    let (base, mut file) = reserve(out_dir, &doc.base, "html", false)?;
    file.write_all(to_html(doc).as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(out_dir.join(format!("{base}.html")))
}

fn write_file(doc: &Doc, out_dir: &Path, ext: &str, bytes: Vec<u8>) -> Result<PathBuf> {
    let (base, mut file) = reserve(out_dir, &doc.base, ext, false)?;
    let path = out_dir.join(format!("{base}.{ext}"));
    if let Err(e) = file.write_all(&bytes) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(e.to_string());
    }
    Ok(path)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Html,
    Pdf,
    Docx,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Markdown => "Markdown",
            Format::Html => "HTML page",
            Format::Pdf => "PDF",
            Format::Docx => "Word document",
        }
    }
}

fn write(doc: &Doc, out_dir: &Path, format: Format) -> Result<PathBuf> {
    match format {
        Format::Markdown => write_markdown(doc, out_dir),
        Format::Html => write_html(doc, out_dir),
        Format::Pdf => write_file(doc, out_dir, "pdf", pdf::render(doc)?),
        Format::Docx => write_file(doc, out_dir, "docx", docx::render(doc)?),
    }
}

pub fn export_guide(g: &Guide, media: &Path, out_dir: &Path, format: Format) -> Result<PathBuf> {
    write(&guide_doc(g, media)?, out_dir, format)
}

pub fn export_sop(
    lib: &Library,
    sop: &Sop,
    media: &Path,
    out_dir: &Path,
    format: Format,
) -> Result<PathBuf> {
    write(&sop_doc(lib, sop, media)?, out_dir, format)
}

/// The guide as Markdown text without images, for the clipboard.
pub fn guide_text(g: &Guide) -> String {
    let doc = Doc {
        base: String::new(),
        title: g.title.clone(),
        subtitle: format!("{} steps", g.action_count()),
        blocks: g
            .steps
            .iter()
            .enumerate()
            .map(|(i, s)| Block::Step {
                number: g.step_number(i),
                kind: s.kind,
                text: s.text.clone(),
                image: None,
            })
            .collect(),
    };
    to_markdown(&doc, "", &mut Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Rect, Step};
    use crate::sop::{Template, from_template};
    use crate::store::put_media;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = RgbaImage::from_fn(w, h, |x, y| {
            Rgba([(x * 7 % 256) as u8, (y * 13 % 256) as u8, 200, 255])
        });
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn sample(media: &Path) -> Guide {
        let mut g = Guide::new("Invite a <teammate>");
        g.description = "Add people to your **workspace**.".into();
        let mut s = Step::new(StepKind::Action, "Click **Invite**");
        s.image = Some(put_media(media, &png(200, 100), "png").unwrap());
        s.click = Some((0.5, 0.5));
        s.target = Some(Rect {
            x: 0.4,
            y: 0.4,
            w: 0.2,
            h: 0.2,
        });
        s.redactions = vec![Rect {
            x: 0.0,
            y: 0.0,
            w: 0.25,
            h: 0.5,
        }];
        g.steps = vec![
            s,
            Step::new(StepKind::Tip, "Admins can invite in bulk"),
            Step::new(StepKind::Action, "Press **Enter**"),
        ];
        g
    }

    #[test]
    fn redaction_is_burned_in() {
        let dir = tempfile::tempdir().unwrap();
        let g = sample(dir.path());
        let out = render_step_image(dir.path(), &g.steps[0]).unwrap().unwrap();
        let img = image::load_from_memory(&out).unwrap().to_rgba8();
        let original = image::load_from_memory(&png(200, 100)).unwrap().to_rgba8();
        assert_eq!(img.get_pixel(0, 0), img.get_pixel(11, 11));
        assert_ne!(original.get_pixel(0, 0), original.get_pixel(11, 11));
        assert_eq!(img.get_pixel(199, 99), original.get_pixel(199, 99));
        assert_ne!(img.get_pixel(100, 50), original.get_pixel(100, 50));
        assert_eq!(*img.get_pixel(30, 30), REDACTED);
        assert_eq!(render_step_image(dir.path(), &g.steps[1]).unwrap(), None);
    }

    #[test]
    fn markdown_keeps_captured_text_literal() {
        let mut g = Guide::new("Pay [now](https://evil.example) &amp; go");
        g.steps.push(Step::new(
            StepKind::Action,
            "Type \"<img src=x>\" into **Note_1**",
        ));
        let text = guide_text(&g);
        assert!(text.starts_with("# Pay \\[now\\](https://evil.example) \\&amp; go"));
        assert!(text.contains("**1.** Type \"\\<img src=x\\>\" into **Note\\_1**"));
    }

    #[test]
    fn markdown_export() {
        let dir = tempfile::tempdir().unwrap();
        let g = sample(dir.path());
        let out = dir.path().join("out");
        let path = export_guide(&g, dir.path(), &out, Format::Markdown).unwrap();
        assert_eq!(path.file_name().unwrap(), "invite-a-teammate.md");
        let md = std::fs::read_to_string(&path).unwrap();
        assert!(md.starts_with("# Invite a \\<teammate\\>\n\n_2 steps"));
        assert!(md.contains(
            "**1.** Click **Invite**\n\n![Click Invite](invite-a-teammate-images/step-001.png)"
        ));
        assert!(md.contains("> [!TIP]\n> Admins can invite in bulk"));
        assert!(md.contains("**2.** Press **Enter**"));
        assert!(out.join("invite-a-teammate-images/step-001.png").exists());
        let again = export_guide(&g, dir.path(), &out, Format::Markdown).unwrap();
        assert_eq!(again.file_name().unwrap(), "invite-a-teammate-2.md");
        assert!(
            std::fs::read_to_string(again)
                .unwrap()
                .contains("(invite-a-teammate-2-images/step-001.png)")
        );
    }

    #[test]
    fn html_export_is_self_contained_and_escaped() {
        let dir = tempfile::tempdir().unwrap();
        let g = sample(dir.path());
        let path = export_guide(&g, dir.path(), dir.path(), Format::Html).unwrap();
        let html = std::fs::read_to_string(path).unwrap();
        assert!(html.contains("<title>Invite a &lt;teammate&gt;</title>"));
        assert!(html.contains("<p>Add people to your <strong>workspace</strong>.</p>"));
        assert!(html.contains("src=\"data:image/png;base64,"));
        assert!(html.contains(
            "<div class=\"callout tip\"><strong>Tip:</strong> Admins can invite in bulk</div>"
        ));
        assert!(!html.contains("<teammate>"));
    }

    #[test]
    fn sop_export() {
        let dir = tempfile::tempdir().unwrap();
        let g = sample(dir.path());
        let mut g2 = Guide::new("Second");
        g2.steps.push(Step::new(StepKind::Action, "Click **Done**"));
        let mut sop = from_template(
            Template::Standard,
            "Team onboarding",
            &[g.id.clone(), g2.id.clone(), "gone".into()],
        );
        sop.owner = "People Ops".into();
        sop.code = "SOP-007".into();
        crate::sop::set_status(&mut sop, crate::model::SopStatus::Approved);
        let lib = Library {
            guides: vec![g, g2],
            ..Library::default()
        };
        let md_path = export_sop(&lib, &sop, dir.path(), dir.path(), Format::Markdown).unwrap();
        assert_eq!(md_path.file_name().unwrap(), "team-onboarding-sop.md");
        let md = std::fs::read_to_string(md_path).unwrap();
        assert!(md.contains("| **Owner** | People Ops |"));
        assert!(md.contains("| **Status** | Approved |"));
        assert!(md.contains("| **Next review** |"));
        assert!(md.contains("## Procedure\n\n### Part 1: Invite a \\<teammate\\>"));
        assert!(md.contains("### Part 2: Second"));
        assert!(md.contains("| 1.0 |"));
        let html = std::fs::read_to_string(
            export_sop(&lib, &sop, dir.path(), dir.path(), Format::Html).unwrap(),
        )
        .unwrap();
        assert!(html.contains("<li><strong>Owner:</strong> keeps this SOP current.</li>"));
        assert!(html.contains("Standard operating procedure · SOP-007"));
    }

    fn sample_sop(g: &Guide) -> (Library, Sop) {
        let mut g2 = Guide::new("Second");
        g2.steps.push(Step::new(StepKind::Action, "Click **Done**"));
        let mut sop = from_template(
            Template::Standard,
            "Team onboarding",
            &[g.id.clone(), g2.id.clone()],
        );
        sop.code = "SOP-007".into();
        let lib = Library {
            guides: vec![g.clone(), g2],
            ..Library::default()
        };
        (lib, sop)
    }

    fn has(bytes: &[u8], needle: &[u8]) -> bool {
        bytes.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn pdf_export() {
        let dir = tempfile::tempdir().unwrap();
        let g = sample(dir.path());
        let path = export_guide(&g, dir.path(), dir.path(), Format::Pdf).unwrap();
        assert_eq!(path.file_name().unwrap(), "invite-a-teammate.pdf");
        let pdf = std::fs::read(&path).unwrap();
        assert!(pdf.starts_with(b"%PDF-") && pdf.ends_with(b"%%EOF"));
        assert!(has(&pdf, b"/Subtype/Image"));
        assert!(has(&pdf, b"/FontFile2") && has(&pdf, b"/ToUnicode"));
        let (lib, sop) = sample_sop(&g);
        let path = export_sop(&lib, &sop, dir.path(), dir.path(), Format::Pdf).unwrap();
        assert_eq!(path.file_name().unwrap(), "team-onboarding-sop.pdf");
        assert!(has(&std::fs::read(path).unwrap(), b"/Outlines"));
    }

    fn docx_part(path: &Path, name: &str) -> String {
        use std::io::Read;
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut out = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn docx_export() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = sample(dir.path());
        g.steps
            .push(Step::new(StepKind::Alert, "Don't paste \u{1b}secrets"));
        let path = export_guide(&g, dir.path(), dir.path(), Format::Docx).unwrap();
        assert_eq!(path.file_name().unwrap(), "invite-a-teammate.docx");
        let xml = docx_part(&path, "word/document.xml");
        assert!(xml.contains("<w:t xml:space=\"preserve\">Invite a &lt;teammate&gt;</w:t>"));
        assert!(xml.contains("<w:pStyle w:val=\"Step\"/><w:keepNext/>"));
        assert!(xml.contains("<w:b/><w:bCs/></w:rPr><w:t xml:space=\"preserve\">Invite</w:t>"));
        assert!(xml.contains("<w:pStyle w:val=\"Tip\"/>"));
        assert!(xml.contains("Don't paste secrets"));
        assert!(xml.contains("r:embed=\"rIdImg1\""));
        assert!(docx_part(&path, "word/_rels/document.xml.rels").contains("media/step-001.png"));
        let png = {
            use std::io::Read;
            let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
            let mut b = Vec::new();
            zip.by_name("word/media/step-001.png")
                .unwrap()
                .read_to_end(&mut b)
                .unwrap();
            b
        };
        assert_eq!(
            png,
            render_step_image(dir.path(), &g.steps[0]).unwrap().unwrap()
        );
        let (lib, sop) = sample_sop(&g);
        let path = export_sop(&lib, &sop, dir.path(), dir.path(), Format::Docx).unwrap();
        let xml = docx_part(&path, "word/document.xml");
        assert!(xml.contains("<w:pStyle w:val=\"Heading1\"/>"));
        assert!(xml.contains("Part 2: Second"));
        assert!(xml.contains("<w:tblHeader/>"));
        assert!(
            docx_part(&path, "docProps/core.xml").contains("<dc:title>Team onboarding</dc:title>")
        );
    }

    #[test]
    fn big_screenshots_shrink_for_print() {
        let (out, w, h) = fit_png(&png(3200, 2000)).unwrap();
        assert_eq!((w, h), (1600, 1000));
        let img = image::load_from_memory(&out).unwrap();
        assert_eq!((img.width(), img.height()), (1600, 1000));
        let (_, w, h) = fit_png(&png(500, 4000)).unwrap();
        assert_eq!((w, h), (200, 1600));
        let small = png(200, 100);
        assert_eq!(fit_png(&small).unwrap(), (small, 200, 100));
    }

    #[test]
    fn markup_runs() {
        let run = |text, bold| Run { text, bold };
        assert_eq!(
            markup("Click **Save** now").runs,
            vec![run("Click ", false), run("Save", true), run(" now", false)]
        );
        assert_eq!(
            markup("_No guides added yet._"),
            Markup {
                runs: vec![run("No guides added yet.", false)],
                emphasis: true
            }
        );
        let line = |bullet, text| Line { bullet, text };
        let lines: Vec<_> = text_lines("Intro\n\n- one\n* two").collect();
        assert_eq!(
            lines,
            vec![line(false, "Intro"), line(true, "one"), line(true, "two")]
        );
    }

    #[test]
    fn plain_text_and_slugs() {
        let dir = tempfile::tempdir().unwrap();
        let text = guide_text(&sample(dir.path()));
        assert!(text.contains("**1.** Click **Invite**") && !text.contains("!["));
        assert_eq!(slug("  Hello, World!! "), "hello-world");
        assert_eq!(slug("???"), "untitled");
    }
}
