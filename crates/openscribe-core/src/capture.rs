//! The capture server: a small HTTP API on 127.0.0.1 that the browser extension sends what it
//! records to. It saves screenshots to the media folder, writes each step's instruction, and
//! hands the app `Capture` events; the app owns the library and decides what to keep.
//!
//! Every call but `GET /v1/health` needs the pairing token in `X-OpenScribe-Token`. The server
//! sends no CORS headers, so a web page can neither read its answers nor send that header.

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;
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
        self.server.unblock();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Ctx {
    token: String,
    media: PathBuf,
    sessions: Mutex<HashSet<Id>>,
    emit: Box<dyn Fn(Capture) + Send + Sync>,
}

/// Starts serving on `127.0.0.1:port` (0 picks a free port).
pub fn serve(port: u16, token: String, media: PathBuf, emit: impl Fn(Capture) + Send + Sync + 'static) -> Result<CaptureServer, String> {
    let server = Arc::new(Server::http(("127.0.0.1", port)).map_err(|e| format!("can't listen on port {port}: {e}"))?);
    let port = server.server_addr().to_ip().map_or(port, |a| a.port());
    let ctx = Ctx { token, media, sessions: Mutex::new(HashSet::new()), emit: Box::new(emit) };
    let srv = server.clone();
    let thread = std::thread::Builder::new()
        .name("openscribe-capture".into())
        .spawn(move || {
            for req in srv.incoming_requests() {
                handle(&ctx, req);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(CaptureServer { server, thread: Some(thread), port })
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
    req.headers().iter().any(|h| h.field.equiv("X-OpenScribe-Token") && constant_time_eq(h.value.as_str().as_bytes(), ctx.token.as_bytes()))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn body(req: &mut Request) -> Result<Vec<u8>, &'static str> {
    if req.body_length().is_some_and(|n| n > MAX_BODY) {
        return Err("body too large");
    }
    let mut buf = Vec::new();
    req.as_reader().take(MAX_BODY as u64 + 1).read_to_end(&mut buf).map_err(|_| "unreadable body")?;
    if buf.len() > MAX_BODY {
        return Err("body too large");
    }
    Ok(buf)
}

fn handle(ctx: &Ctx, mut req: Request) {
    let url = req.url().split('?').next().unwrap_or("").to_string();
    let parts: Vec<&str> = url.trim_matches('/').split('/').collect();
    let method = req.method().clone();
    if method == Method::Get && parts == ["v1", "health"] {
        return reply(req, 200, json!({ "app": "openscribe", "version": env!("CARGO_PKG_VERSION") }));
    }
    if !authorised(ctx, &req) {
        return reply(req, 401, json!({ "error": "pair the extension with the token from OpenScribe's settings" }));
    }
    let bytes = match body(&mut req) {
        Ok(b) => b,
        Err(e) => return reply(req, 413, json!({ "error": e })),
    };
    match (method, parts.as_slice()) {
        (Method::Get, ["v1", "ping"]) => reply(req, 200, json!({ "ok": true })),
        (Method::Post, ["v1", "sessions"]) => {
            let start: StartIn = serde_json::from_slice(&bytes).unwrap_or_default();
            let title = if start.title.trim().is_empty() { describe::guide_title(&start.page_title, &start.url) } else { start.title.trim().to_string() };
            let mut guide = Guide::new(title);
            guide.recording = true;
            let id = guide.id.clone();
            ctx.sessions.lock().map(|mut s| s.insert(id.clone())).ok();
            (ctx.emit)(Capture::Started(guide));
            reply(req, 201, json!({ "guide_id": id }))
        }
        (Method::Post, ["v1", "sessions", id, "steps"]) => {
            if !ctx.sessions.lock().is_ok_and(|s| s.contains(*id)) {
                return reply(req, 404, json!({ "error": "no such recording" }));
            }
            let input: StepIn = match serde_json::from_slice(&bytes) {
                Ok(v) => v,
                Err(e) => return reply(req, 400, json!({ "error": e.to_string() })),
            };
            match build_step(ctx, input) {
                Ok(step) => {
                    let step_id = step.id.clone();
                    (ctx.emit)(Capture::Step { guide: id.to_string(), step });
                    reply(req, 201, json!({ "step_id": step_id }))
                }
                Err(e) => reply(req, 400, json!({ "error": e })),
            }
        }
        (Method::Post, ["v1", "sessions", id, "finish"]) => {
            if !ctx.sessions.lock().is_ok_and(|mut s| s.remove(*id)) {
                return reply(req, 404, json!({ "error": "no such recording" }));
            }
            (ctx.emit)(Capture::Finished { guide: id.to_string() });
            reply(req, 200, json!({ "ok": true }))
        }
        _ => reply(req, 404, json!({ "error": "not found" })),
    }
}

fn decode_screenshot(ctx: &Ctx, data_url: &str) -> Result<String, String> {
    let (ext, b64) = if let Some(b) = data_url.strip_prefix("data:image/png;base64,") {
        ("png", b)
    } else if let Some(b) = data_url.strip_prefix("data:image/jpeg;base64,") {
        ("jpg", b)
    } else {
        return Err("screenshot must be a PNG or JPEG data URL".into());
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| format!("screenshot: {e}"))?;
    let format = image::guess_format(&bytes).map_err(|e| format!("screenshot: {e}"))?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
        return Err("screenshot is not a PNG or JPEG".into());
    }
    put_media(&ctx.media, &bytes, ext)
}

fn build_step(ctx: &Ctx, input: StepIn) -> Result<Step, String> {
    let mut step = Step::new(StepKind::Action, describe::describe(&input.event));
    if !input.event.url.is_empty() {
        step.url = Some(input.event.url.clone());
    }
    if let Some(shot) = &input.screenshot {
        step.image = Some(decode_screenshot(ctx, shot)?);
    }
    if let Some(vp) = input.viewport.filter(|v| v.w > 0.0 && v.h > 0.0) {
        if let Some(p) = input.point.filter(|_| input.event.kind == EventKind::Click) {
            step.click = Some(((p.x / vp.w).clamp(0.0, 1.0), (p.y / vp.h).clamp(0.0, 1.0)));
        }
        if let Some(r) = input.rect {
            let rect = Rect { x: r.x / vp.w, y: r.y / vp.h, w: r.w / vp.w, h: r.h / vp.h }.clamped();
            step.target = (!rect.is_empty()).then_some(rect);
        }
    }
    Ok(step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;
    use std::sync::mpsc;

    fn http(port: u16, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, serde_json::Value) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let auth = token.map_or(String::new(), |t| format!("X-OpenScribe-Token: {t}\r\n"));
        write!(s, "{method} {path} HTTP/1.1\r\nHost: localhost\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let status = out[9..12].parse().unwrap();
        assert!(!out.to_ascii_lowercase().contains("access-control-allow-origin"));
        let json = out.split("\r\n\r\n").nth(1).map(|b| serde_json::from_str(b).unwrap_or(serde_json::Value::Null)).unwrap();
        (status, json)
    }

    fn png_data_url() -> String {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner()))
    }

    #[test]
    fn records_a_session() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let server = serve(0, "secret".into(), dir.path().to_path_buf(), move |c| tx.lock().unwrap().send(c).unwrap()).unwrap();
        let port = server.port();

        assert_eq!(http(port, "GET", "/v1/health", None, "").0, 200);
        assert_eq!(http(port, "POST", "/v1/sessions", None, "{}").0, 401);
        assert_eq!(http(port, "POST", "/v1/sessions", Some("wrong!"), "{}").0, 401);
        assert_eq!(http(port, "GET", "/v1/ping", Some("secret"), "").0, 200);

        let (status, res) = http(port, "POST", "/v1/sessions", Some("secret"), r#"{"url":"https://app.example.com/x","page_title":"Billing"}"#);
        assert_eq!(status, 201);
        let id = res["guide_id"].as_str().unwrap().to_string();
        let Capture::Started(g) = rx.recv().unwrap() else { panic!() };
        assert_eq!((g.id.as_str(), g.title.as_str(), g.recording), (id.as_str(), "How to use Billing", true));

        let step = json!({
            "kind": "click", "url": "https://app.example.com/x",
            "target": { "tag": "button", "text": "Pay now" },
            "screenshot": png_data_url(),
            "point": { "x": 50, "y": 25 },
            "rect": { "x": 40, "y": 20, "w": 20, "h": 10 },
            "viewport": { "x": 0, "y": 0, "w": 100, "h": 50 }
        });
        let (status, _) = http(port, "POST", &format!("/v1/sessions/{id}/steps"), Some("secret"), &step.to_string());
        assert_eq!(status, 201);
        let Capture::Step { guide, step } = rx.recv().unwrap() else { panic!() };
        assert_eq!(guide, id);
        assert_eq!(step.text, "Click **Pay now**");
        assert_eq!(step.click, Some((0.5, 0.5)));
        assert_eq!(step.target, Some(Rect { x: 0.4, y: 0.4, w: 0.2, h: 0.2 }));
        assert!(dir.path().join(step.image.unwrap()).exists());

        let bad = json!({ "kind": "click", "screenshot": "data:text/html;base64,PGI+" });
        assert_eq!(http(port, "POST", &format!("/v1/sessions/{id}/steps"), Some("secret"), &bad.to_string()).0, 400);
        let lying = json!({ "kind": "click", "screenshot": "data:image/png;base64,PGI+" });
        assert_eq!(http(port, "POST", &format!("/v1/sessions/{id}/steps"), Some("secret"), &lying.to_string()).0, 400);
        assert_eq!(http(port, "POST", "/v1/sessions/nope/steps", Some("secret"), &step_json()).0, 404);

        assert_eq!(http(port, "POST", &format!("/v1/sessions/{id}/finish"), Some("secret"), "").0, 200);
        assert_eq!(rx.recv().unwrap(), Capture::Finished { guide: id.clone() });
        assert_eq!(http(port, "POST", &format!("/v1/sessions/{id}/finish"), Some("secret"), "").0, 404);
        drop(server);
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }

    fn step_json() -> String {
        json!({ "kind": "key", "key": "Enter" }).to_string()
    }
}
