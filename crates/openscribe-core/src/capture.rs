//! Every call needs the pairing token in `X-OpenScribe-Token`. The server sends no CORS
//! headers, so a web page can neither read its answers nor send that header.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use base64::Engine;
use serde::Deserialize;
use serde_json::json;
use tiny_http::{Header, Method, Request, Response, Server};

use crate::describe::{self, Event, EventKind};
use crate::model::{Guide, Id, Rect, Step, StepKind, new_id};
use crate::store::put_media;

pub const DEFAULT_PORT: u16 = 7457;
const MAX_BODY: usize = 24 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Capture {
    Started(Guide),
    Step { guide: Id, step: Step },
    Finished { guide: Id },
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
struct Point {
    x: f32,
    y: f32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
struct Box2 {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Debug, Deserialize)]
struct StepIn {
    #[serde(flatten)]
    event: Event,
    /// A `data:image/png;base64,…` or `data:image/jpeg;base64,…` URL of the visible tab.
    screenshot: Option<String>,
    /// Where the pointer was, in CSS pixels of the viewport.
    point: Option<Point>,
    /// The element's box, in CSS pixels of the viewport.
    rect: Option<Box2>,
    viewport: Option<Box2>,
    #[serde(default)]
    masks: Vec<Box2>,
    at: Option<u64>,
    since: Option<u64>,
    #[serde(default)]
    fields: Vec<String>,
    shot_start: Option<u64>,
    shot_end: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct StartIn {
    title: String,
    url: String,
    page_title: String,
}

pub fn new_token() -> String {
    format!("{}{}", new_id(), new_id())
}

pub struct CaptureServer {
    server: Arc<Server>,
    stopping: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<JoinHandle<()>>,
    port: u16,
}

impl CaptureServer {
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for CaptureServer {
    fn drop(&mut self) {
        self.stopping
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.server.unblock();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Session {
    joined: Option<Id>,
    covering: bool,
    seen: std::time::Instant,
    closing: Option<u64>,
}

pub const DRAIN_MS: u64 = 3000;

const COVER_TTL: std::time::Duration = std::time::Duration::from_secs(90);
const SWEEP_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Default)]
struct Open {
    attach: Option<Id>,
    pauses: Vec<(u64, Option<u64>)>,
    sessions: HashMap<Id, Session>,
    tainted: std::collections::HashSet<String>,
    in_flight: usize,
}

fn field_key(t: &describe::Target) -> Option<String> {
    let named = !(t.label.is_empty() && t.name.is_empty() && t.placeholder.is_empty());
    named.then(|| {
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}",
            t.tag, t.label, t.name, t.placeholder
        )
    })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Open {
    fn paused_during(&self, from: u64, to: u64) -> bool {
        self.pauses
            .iter()
            .any(|(start, end)| *start <= to && end.is_none_or(|e| e > from))
    }
}

enum Route {
    Missing,
    Paused {
        tainted: bool,
    },
    Guide {
        guide: Id,
        keep_image: bool,
        private: bool,
        joined: bool,
    },
}

/// The browser sessions the server has open. While `attach_to` names a guide, new sessions add
/// their steps to it instead of starting a guide of their own, and stop when it stops.
#[derive(Default)]
pub struct Sessions(Mutex<Open>);

impl Sessions {
    fn lock(&self) -> std::sync::MutexGuard<'_, Open> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn attach_to(&self, guide: Option<Id>) -> bool {
        let mut o = self.lock();
        let now = now_ms();
        o.sessions
            .retain(|_, s| s.closing.is_none_or(|c| now.saturating_sub(c) <= DRAIN_MS));
        let mut draining = false;
        if guide.is_none() {
            for s in o.sessions.values_mut().filter(|s| s.joined.is_some()) {
                s.closing.get_or_insert(now);
                draining = true;
            }
            if let Some((_, end @ None)) = o.pauses.last_mut() {
                *end = Some(now);
            }
        } else if !o.sessions.values().any(|s| s.closing.is_some()) {
            o.pauses.clear();
            o.tainted.clear();
        }
        o.attach = guide;
        draining
    }

    pub fn set_paused(&self, paused: bool) {
        let mut o = self.lock();
        let now = now_ms();
        match (paused, o.pauses.last_mut()) {
            (true, Some((_, None))) => {}
            (true, _) => o.pauses.push((now, None)),
            (false, Some((_, end @ None))) => *end = Some(now),
            (false, _) => {}
        }
    }

    fn tainted(&self) -> Vec<String> {
        self.lock().tainted.iter().cloned().collect()
    }

    pub fn settled(&self) -> bool {
        self.lock().in_flight == 0
    }

    pub fn expire(&self) -> Vec<Id> {
        let mut o = self.lock();
        let now = now_ms();
        let mut finished = Vec::new();
        o.sessions.retain(|id, s| {
            if s.closing.is_some_and(|c| now.saturating_sub(c) > DRAIN_MS) {
                return false;
            }
            if s.joined.is_none() && s.seen.elapsed() > COVER_TTL {
                finished.push(id.clone());
                return false;
            }
            true
        });
        finished
    }

    fn landed(&self) {
        let mut o = self.lock();
        o.in_flight = o.in_flight.saturating_sub(1);
    }

    pub fn covering(&self) -> bool {
        self.lock().sessions.values().any(|s| {
            s.joined.is_some() && s.closing.is_none() && s.covering && s.seen.elapsed() < COVER_TTL
        })
    }

    fn open(&self) -> (Id, Option<Id>) {
        let mut o = self.lock();
        let session = new_id();
        let joined = o.attach.clone();
        o.sessions.insert(
            session.clone(),
            Session {
                joined: joined.clone(),
                covering: true,
                seen: std::time::Instant::now(),
                closing: None,
            },
        );
        (session, joined)
    }

    fn route(&self, session: &str, input: &StepIn) -> Route {
        let mut o = self.lock();
        let Some(open) = o.sessions.get_mut(session) else {
            return Route::Missing;
        };
        open.seen = std::time::Instant::now();
        let (joined, closing) = (open.joined.clone(), open.closing);
        let Some(joined) = joined else {
            return Route::Guide {
                guide: session.to_string(),
                keep_image: true,
                private: false,
                joined: false,
            };
        };
        let at = input.at.unwrap_or_else(now_ms);
        if let Some(stopped) = closing {
            if now_ms().saturating_sub(stopped) > DRAIN_MS {
                o.sessions.remove(session);
                return Route::Missing;
            }
            if at >= stopped {
                return Route::Missing;
            }
        }
        let typed = input.event.kind == EventKind::Input;
        let keys: Vec<String> = if typed {
            input
                .fields
                .iter()
                .filter(|f| !f.is_empty())
                .cloned()
                .chain(field_key(&input.event.target))
                .collect()
        } else {
            Vec::new()
        };
        if o.paused_during(input.since.unwrap_or(at).min(at), at) {
            let tainted = !keys.is_empty();
            o.tainted.extend(keys);
            return Route::Paused { tainted };
        }
        let start = input.shot_start.unwrap_or(at);
        let end = input.shot_end.unwrap_or(start).max(start);
        let after_stop = closing.is_some_and(|stopped| end >= stopped);
        let private = keys.iter().any(|k| o.tainted.contains(k));
        o.in_flight += 1;
        Route::Guide {
            guide: joined,
            keep_image: !o.paused_during(start, end) && !after_stop,
            private,
            joined: true,
        }
    }

    fn cover(&self, session: &str, covering: bool) -> bool {
        self.lock()
            .sessions
            .get_mut(session)
            .map(|s| {
                s.covering = covering;
                s.seen = std::time::Instant::now();
            })
            .is_some()
    }

    fn close(&self, session: &str) -> Option<Option<Id>> {
        self.lock().sessions.remove(session).map(|s| s.joined)
    }
}

struct Ctx {
    token: String,
    media: PathBuf,
    sessions: Arc<Sessions>,
    emit: Box<dyn Fn(Capture) + Send + Sync>,
}

/// Starts serving on `127.0.0.1:port` (0 picks a free port).
pub fn serve(
    port: u16,
    token: String,
    media: PathBuf,
    sessions: Arc<Sessions>,
    emit: impl Fn(Capture) + Send + Sync + 'static,
) -> Result<CaptureServer, String> {
    let server = Arc::new(
        Server::http(("127.0.0.1", port))
            .map_err(|e| format!("can't listen on port {port}: {e}"))?,
    );
    let port = server.server_addr().to_ip().map_or(port, |a| a.port());
    let ctx = Ctx {
        token,
        media,
        sessions,
        emit: Box::new(emit),
    };
    let srv = server.clone();
    let stopping = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop = stopping.clone();
    let thread = std::thread::Builder::new()
        .name("openscribe-capture".into())
        .spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                if let Ok(Some(req)) = srv.recv_timeout(SWEEP_EVERY) {
                    handle(&ctx, req);
                }
                for guide in ctx.sessions.expire() {
                    (ctx.emit)(Capture::Finished { guide });
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(CaptureServer {
        server,
        stopping,
        thread: Some(thread),
        port,
    })
}

fn reply(req: Request, status: u16, body: serde_json::Value) {
    let header = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).ok();
    let mut res = Response::from_string(body.to_string()).with_status_code(status);
    if let Some(h) = header {
        res = res.with_header(h);
    }
    let _ = req.respond(res);
}

fn authorised(ctx: &Ctx, req: &Request) -> bool {
    req.headers().iter().any(|h| {
        h.field.equiv("X-OpenScribe-Token")
            && constant_time_eq(h.value.as_str().as_bytes(), ctx.token.as_bytes())
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn body(req: &mut Request) -> Result<Vec<u8>, &'static str> {
    if req.body_length().is_some_and(|n| n > MAX_BODY) {
        return Err("body too large");
    }
    let mut buf = Vec::new();
    req.as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|_| "unreadable body")?;
    if buf.len() > MAX_BODY {
        return Err("body too large");
    }
    Ok(buf)
}

fn handle(ctx: &Ctx, mut req: Request) {
    let url = req.url().split('?').next().unwrap_or("").to_string();
    let parts: Vec<&str> = url.trim_matches('/').split('/').collect();
    let method = req.method().clone();
    if !authorised(ctx, &req) {
        return reply(
            req,
            401,
            json!({ "error": "pair the extension with the token from OpenScribe's settings" }),
        );
    }
    let bytes = match body(&mut req) {
        Ok(b) => b,
        Err(e) => return reply(req, 413, json!({ "error": e })),
    };
    match (method, parts.as_slice()) {
        (Method::Get, ["v1", "ping"]) => reply(req, 200, json!({ "ok": true })),
        (Method::Post, ["v1", "sessions"]) => {
            let start: StartIn = serde_json::from_slice(&bytes).unwrap_or_default();
            let (session, attached) = ctx.sessions.open();
            let tainted = ctx.sessions.tainted();
            if attached.is_none() {
                let title = if start.title.trim().is_empty() {
                    describe::guide_title(&start.page_title, &start.url)
                } else {
                    start.title.trim().to_string()
                };
                let mut guide = Guide::new(title);
                guide.id = session.clone();
                guide.recording = true;
                (ctx.emit)(Capture::Started(guide));
            }
            reply(
                req,
                201,
                json!({ "guide_id": session, "tainted": if attached.is_some() { tainted } else { Vec::new() } }),
            )
        }
        (Method::Post, ["v1", "sessions", id, "steps"]) => {
            let input: StepIn = match serde_json::from_slice(&bytes) {
                Ok(v) => v,
                Err(e) => return reply(req, 400, json!({ "error": e.to_string() })),
            };
            let mut input = input;
            let guide = match ctx.sessions.route(id, &input) {
                Route::Missing => return reply(req, 404, json!({ "error": "no such recording" })),
                Route::Paused { tainted } => {
                    return reply(req, 202, json!({ "paused": true, "taint": tainted }));
                }
                Route::Guide {
                    guide,
                    keep_image,
                    private,
                    joined,
                } => {
                    if !keep_image {
                        input.screenshot = None;
                    }
                    if private {
                        input.event.target.sensitive = true;
                        input.event.value.clear();
                        input.masks.extend(input.rect);
                        if input.rect.is_none() {
                            input.screenshot = None;
                        }
                    }
                    (guide, joined, private)
                }
            };
            let (guide, joined, private) = guide;
            let built = build_step(ctx, input);
            let step_id = built
                .as_ref()
                .map(|step| step.id.clone())
                .map_err(Clone::clone);
            if let Ok(step) = built {
                (ctx.emit)(Capture::Step { guide, step });
            }
            if joined {
                ctx.sessions.landed();
            }
            match step_id {
                Ok(step_id) => reply(req, 201, json!({ "step_id": step_id, "taint": private })),
                Err(e) => reply(req, 400, json!({ "error": e })),
            }
        }
        (Method::Post, ["v1", "sessions", id, "cover"]) => {
            let covering = serde_json::from_slice::<serde_json::Value>(&bytes)
                .ok()
                .and_then(|v| v["covering"].as_bool())
                .unwrap_or(true);
            if ctx.sessions.cover(id, covering) {
                reply(req, 200, json!({ "ok": true }))
            } else {
                reply(req, 404, json!({ "error": "no such recording" }))
            }
        }
        (Method::Post, ["v1", "sessions", id, "finish"]) => {
            match ctx.sessions.close(id) {
                None => return reply(req, 404, json!({ "error": "no such recording" })),
                Some(None) => (ctx.emit)(Capture::Finished {
                    guide: id.to_string(),
                }),
                Some(Some(_)) => {}
            }
            reply(req, 200, json!({ "ok": true }))
        }
        _ => reply(req, 404, json!({ "error": "not found" })),
    }
}

fn decode_screenshot(data_url: &str) -> Result<Vec<u8>, String> {
    let b64 = data_url
        .strip_prefix("data:image/png;base64,")
        .or_else(|| data_url.strip_prefix("data:image/jpeg;base64,"))
        .ok_or("screenshot must be a PNG or JPEG data URL")?;
    base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("screenshot: {e}"))
}

pub struct StepParts<'a> {
    pub event: &'a Event,
    pub image: Option<&'a [u8]>,
    pub click: Option<(f32, f32)>,
    pub target: Option<Rect>,
    pub redactions: Vec<Rect>,
    pub at: Option<u64>,
}

pub fn make_step(media: &Path, parts: StepParts) -> Result<Step, String> {
    let mut step = Step::new(StepKind::Action, describe::describe(parts.event));
    step.at = parts.at;
    if !parts.event.url.is_empty() {
        step.url = Some(parts.event.url.clone());
    }
    let Some(bytes) = parts.image else {
        return Ok(step);
    };
    let ext = match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpg",
        _ => return Err("screenshot is not a PNG or JPEG".into()),
    };
    let redactions: Vec<Rect> = parts
        .redactions
        .into_iter()
        .map(Rect::clamped)
        .filter(|r| !r.is_empty())
        .collect();
    let covered = if redactions.is_empty() {
        None
    } else {
        Some(burn(bytes, ext, &redactions)?)
    };
    step.image = Some(put_media(media, covered.as_deref().unwrap_or(bytes), ext)?);
    let mut unique: Vec<Rect> = Vec::new();
    for r in redactions {
        if !unique.iter().any(|u| {
            (u.x - r.x).abs() < 1e-4
                && (u.y - r.y).abs() < 1e-4
                && (u.w - r.w).abs() < 1e-4
                && (u.h - r.h).abs() < 1e-4
        }) {
            unique.push(r);
        }
    }
    step.redactions = unique;
    step.click = parts
        .click
        .filter(|_| parts.event.kind == EventKind::Click)
        .map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
    step.target = parts.target.map(Rect::clamped).filter(|r| !r.is_empty());
    Ok(step)
}

fn burn(bytes: &[u8], ext: &str, redactions: &[Rect]) -> Result<Vec<u8>, String> {
    let mut img = image::load_from_memory(bytes)
        .map_err(|e| format!("screenshot: {e}"))?
        .to_rgba8();
    for r in redactions {
        crate::export::cover(&mut img, *r);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    if ext == "png" {
        img.write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
    } else {
        let rgb = image::DynamicImage::ImageRgba8(img).into_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88)
            .encode_image(&rgb)
            .map_err(|e| e.to_string())?;
    }
    Ok(out.into_inner())
}

fn build_step(ctx: &Ctx, input: StepIn) -> Result<Step, String> {
    let image = input
        .screenshot
        .as_deref()
        .map(decode_screenshot)
        .transpose()?;
    let vp = input.viewport.filter(|v| v.w > 0.0 && v.h > 0.0);
    let frac = |r: Box2| {
        vp.map(|v| Rect {
            x: r.x / v.w,
            y: r.y / v.h,
            w: r.w / v.w,
            h: r.h / v.h,
        })
    };
    make_step(
        &ctx.media,
        StepParts {
            event: &input.event,
            image: image.as_deref(),
            click: vp.zip(input.point).map(|(v, p)| (p.x / v.w, p.y / v.h)),
            target: input.rect.and_then(frac),
            redactions: input.masks.into_iter().filter_map(frac).collect(),
            at: input.since.or(input.at),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;
    use std::sync::mpsc;

    fn http(
        port: u16,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: &str,
    ) -> (u16, serde_json::Value) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let auth = token.map_or(String::new(), |t| format!("X-OpenScribe-Token: {t}\r\n"));
        write!(s, "{method} {path} HTTP/1.1\r\nHost: localhost\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let status = out[9..12].parse().unwrap();
        assert!(
            !out.to_ascii_lowercase()
                .contains("access-control-allow-origin")
        );
        let json = out
            .split("\r\n\r\n")
            .nth(1)
            .map(|b| serde_json::from_str(b).unwrap_or(serde_json::Value::Null))
            .unwrap();
        (status, json)
    }

    fn png_data_url() -> String {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(out.into_inner())
        )
    }

    #[test]
    fn records_a_session() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let sessions = Arc::new(Sessions::default());
        let server = serve(
            0,
            "secret".into(),
            dir.path().to_path_buf(),
            sessions.clone(),
            move |c| tx.lock().unwrap().send(c).unwrap(),
        )
        .unwrap();
        let port = server.port();

        assert_eq!(http(port, "GET", "/v1/health", None, "").0, 401);
        assert_eq!(http(port, "POST", "/v1/sessions", None, "{}").0, 401);
        assert_eq!(
            http(port, "POST", "/v1/sessions", Some("wrong!"), "{}").0,
            401
        );
        assert_eq!(http(port, "GET", "/v1/ping", Some("secret"), "").0, 200);

        let (status, res) = http(
            port,
            "POST",
            "/v1/sessions",
            Some("secret"),
            r#"{"url":"https://app.example.com/x","page_title":"Billing"}"#,
        );
        assert_eq!(status, 201);
        let id = res["guide_id"].as_str().unwrap().to_string();
        let Capture::Started(g) = rx.recv().unwrap() else {
            panic!()
        };
        assert_eq!(
            (g.id.as_str(), g.title.as_str(), g.recording),
            (id.as_str(), "How to use Billing", true)
        );

        let step = json!({
            "kind": "click", "url": "https://app.example.com/x",
            "target": { "tag": "button", "text": "Pay now" },
            "screenshot": png_data_url(),
            "point": { "x": 50, "y": 25 },
            "rect": { "x": 40, "y": 20, "w": 20, "h": 10 },
            "viewport": { "x": 0, "y": 0, "w": 100, "h": 50 },
            "masks": [{ "x": 0, "y": 0, "w": 50, "h": 10 }]
        });
        let (status, _) = http(
            port,
            "POST",
            &format!("/v1/sessions/{id}/steps"),
            Some("secret"),
            &step.to_string(),
        );
        assert_eq!(status, 201);
        let Capture::Step { guide, step } = rx.recv().unwrap() else {
            panic!()
        };
        assert_eq!(guide, id);
        assert_eq!(step.text, "Click **Pay now**");
        assert_eq!(step.click, Some((0.5, 0.5)));
        assert_eq!(
            step.target,
            Some(Rect {
                x: 0.4,
                y: 0.4,
                w: 0.2,
                h: 0.2
            })
        );
        assert_eq!(
            step.redactions,
            vec![Rect {
                x: 0.0,
                y: 0.0,
                w: 0.5,
                h: 0.2
            }]
        );
        let stored = image::open(dir.path().join(step.image.as_ref().unwrap()))
            .unwrap()
            .to_rgba8();
        assert_eq!(stored.get_pixel(0, 0).0, [82, 82, 91, 255]);
        assert_eq!(stored.get_pixel(3, 3).0, [1, 2, 3, 255]);
        assert!(!sessions.covering());
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{id}/cover"),
                Some("secret"),
                r#"{"covering":false}"#
            )
            .0,
            200
        );
        assert!(dir.path().join(step.image.unwrap()).exists());

        let bad = json!({ "kind": "click", "screenshot": "data:text/html;base64,PGI+" });
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{id}/steps"),
                Some("secret"),
                &bad.to_string()
            )
            .0,
            400
        );
        let lying = json!({ "kind": "click", "screenshot": "data:image/png;base64,PGI+" });
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{id}/steps"),
                Some("secret"),
                &lying.to_string()
            )
            .0,
            400
        );
        assert_eq!(
            http(
                port,
                "POST",
                "/v1/sessions/nope/steps",
                Some("secret"),
                &step_json()
            )
            .0,
            404
        );

        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{id}/finish"),
                Some("secret"),
                ""
            )
            .0,
            200
        );
        assert_eq!(rx.recv().unwrap(), Capture::Finished { guide: id.clone() });
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{id}/finish"),
                Some("secret"),
                ""
            )
            .0,
            404
        );
        assert!(!sessions.covering());

        sessions.attach_to(Some("desktop".into()));
        let (_, res) = http(port, "POST", "/v1/sessions", Some("secret"), "{}");
        let joined = res["guide_id"].as_str().unwrap().to_string();
        assert!(sessions.covering());
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &step_json()
            )
            .0,
            201
        );
        assert!(matches!(rx.recv().unwrap(), Capture::Step { guide, .. } if guide == "desktop"));
        let before = now_ms() - 1;
        sessions.set_paused(true);
        let during = now_ms();
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &step_json()
            )
            .0,
            202
        );
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &json!({ "kind": "key", "at": before }).to_string()
            )
            .0,
            201
        );
        assert!(matches!(rx.recv().unwrap(), Capture::Step { guide, .. } if guide == "desktop"));
        std::thread::sleep(std::time::Duration::from_millis(5));
        sessions.set_paused(false);
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &json!({ "kind": "key", "at": during }).to_string()
            )
            .0,
            202
        );
        let after = now_ms() + 1;
        let typed =
            json!({ "kind": "input", "value": "secret", "since": during, "at": after }).to_string();
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &typed
            )
            .0,
            202
        );
        let late_shot = json!({ "kind": "click", "at": before, "shot_start": before, "shot_end": during, "screenshot": png_data_url() }).to_string();
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &late_shot
            )
            .0,
            201
        );
        assert!(matches!(rx.recv().unwrap(), Capture::Step { step, .. } if step.image.is_none()));
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &step_json()
            )
            .0,
            201
        );
        assert!(matches!(rx.recv().unwrap(), Capture::Step { guide, .. } if guide == "desktop"));
        sessions.set_paused(true);
        let paused_at = now_ms();
        std::thread::sleep(std::time::Duration::from_millis(5));
        sessions.set_paused(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let before_stop = now_ms();
        std::thread::sleep(std::time::Duration::from_millis(5));
        sessions.attach_to(None);
        assert!(!sessions.covering());
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &json!({ "kind": "key", "at": paused_at }).to_string()
            )
            .0,
            202
        );
        let late = json!({ "kind": "click", "at": before_stop, "shot_start": before_stop, "shot_end": now_ms(), "screenshot": png_data_url() }).to_string();
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &late
            )
            .0,
            201
        );
        assert!(matches!(rx.recv().unwrap(), Capture::Step { step, .. } if step.image.is_none()));
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &json!({ "kind": "key", "at": before_stop }).to_string()
            )
            .0,
            201
        );
        assert!(
            matches!(rx.recv().unwrap(), Capture::Step { step, .. } if step.at == Some(before_stop))
        );
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &step_json()
            )
            .0,
            404
        );
        assert!(rx.try_recv().is_err());
        drop(server);
    }

    #[test]
    fn silent_browser_sessions_finish_their_guide() {
        let sessions = Sessions::default();
        let (alone, _) = sessions.open();
        sessions.attach_to(Some("desktop".into()));
        let (joined, _) = sessions.open();
        assert!(sessions.expire().is_empty());
        for s in sessions.lock().sessions.values_mut() {
            s.seen -= COVER_TTL * 2;
        }
        assert_eq!(sessions.expire(), vec![alone]);
        assert!(sessions.lock().sessions.contains_key(&joined));
    }

    #[test]
    fn fields_typed_into_while_paused_stay_private() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let sessions = Arc::new(Sessions::default());
        let server = serve(
            0,
            "secret".into(),
            dir.path().to_path_buf(),
            sessions.clone(),
            move |c| tx.lock().unwrap().send(c).unwrap(),
        )
        .unwrap();
        let port = server.port();
        sessions.attach_to(Some("desktop".into()));
        let (_, res) = http(port, "POST", "/v1/sessions", Some("secret"), "{}");
        let joined = res["guide_id"].as_str().unwrap().to_string();
        let note = |value: &str, at: u64| {
            json!({ "kind": "input", "value": value, "at": at, "target": { "tag": "textarea", "label": "Note" }, "rect": { "x": 0, "y": 0, "w": 50, "h": 10 }, "viewport": { "x": 0, "y": 0, "w": 100, "h": 50 } }).to_string()
        };
        sessions.set_paused(true);
        let (status, res) = http(
            port,
            "POST",
            &format!("/v1/sessions/{joined}/steps"),
            Some("secret"),
            &note("private", now_ms()),
        );
        assert_eq!((status, res["taint"].as_bool()), (202, Some(true)));
        std::thread::sleep(std::time::Duration::from_millis(5));
        sessions.set_paused(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let (status, res) = http(
            port,
            "POST",
            &format!("/v1/sessions/{joined}/steps"),
            Some("secret"),
            &note("private and more", now_ms()),
        );
        assert_eq!((status, res["taint"].as_bool()), (201, Some(true)));
        let Capture::Step { step, .. } = rx.recv().unwrap() else {
            panic!()
        };
        assert!(!step.text.contains("private"), "{}", step.text);
        assert!(sessions.settled());
        let unnamed = |value: &str, at: u64| {
            json!({ "kind": "input", "value": value, "at": at, "fields": ["id\u{1f}x1"], "target": { "tag": "input" } }).to_string()
        };
        sessions.set_paused(true);
        let (status, res) = http(
            port,
            "POST",
            &format!("/v1/sessions/{joined}/steps"),
            Some("secret"),
            &unnamed("hidden", now_ms()),
        );
        assert_eq!((status, res["taint"].as_bool()), (202, Some(true)));
        std::thread::sleep(std::time::Duration::from_millis(5));
        sessions.set_paused(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &unnamed("hidden too", now_ms())
            )
            .0,
            201
        );
        let Capture::Step { step, .. } = rx.recv().unwrap() else {
            panic!()
        };
        assert!(!step.text.contains("hidden"), "{}", step.text);
        let relabelled = json!({ "kind": "input", "value": "hidden again", "at": now_ms(), "fields": ["id\u{1f}x1"], "target": { "tag": "input", "label": "Coupon (invalid)" } }).to_string();
        assert_eq!(
            http(
                port,
                "POST",
                &format!("/v1/sessions/{joined}/steps"),
                Some("secret"),
                &relabelled
            )
            .0,
            201
        );
        let Capture::Step { step, .. } = rx.recv().unwrap() else {
            panic!()
        };
        assert!(!step.text.contains("hidden"), "{}", step.text);
        let (_, rejoined) = http(port, "POST", "/v1/sessions", Some("secret"), "{}");
        assert!(
            rejoined["tainted"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k == "id\u{1f}x1")
        );
        drop(server);
    }

    fn step_json() -> String {
        json!({ "kind": "key", "key": "Enter" }).to_string()
    }
}
