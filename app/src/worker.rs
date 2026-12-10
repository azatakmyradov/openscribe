use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use openscribe_core::capture::{self, Capture, CaptureServer, Sessions};
use openscribe_core::export::{self, Format};
use openscribe_core::model::{Feedback, Guide, Id, Library, Sop, Step, StepKind};
use openscribe_core::store::{Store, put_media};
use rune::Waker;

use crate::desktop;

pub enum Cmd {
    SaveGuide(Guide),
    DeleteGuide(Id),
    SaveSop(Sop),
    DeleteSop(Id),
    SaveFeedback(Feedback),
    DeleteFeedback(Id),
    Setting(&'static str, String),
    ExportGuide(Guide, Format),
    ExportSop(Library, Sop, Format),
    Import { guide: Id, files: Vec<PathBuf> },
    Listen(u16),
    Record,
    Pause(bool),
    StopRecording,
    Shutdown(Sender<()>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Desktop {
    Idle,
    Recording { guide: Id, paused: bool },
}

#[derive(Debug)]
pub enum Msg {
    Ready(Box<Ready>),
    Listening(Result<u16, String>),
    Capture(Capture),
    Exported(Result<PathBuf, String>),
    Imported {
        guide: Id,
        steps: Vec<Step>,
        failed: usize,
    },
    Desktop(Desktop),
    Retitle {
        guide: Id,
        title: String,
        only_if: String,
    },
    Error(String),
}

#[derive(Debug)]
pub struct Ready {
    pub lib: Library,
    pub media: PathBuf,
    pub exports: PathBuf,
    pub data: PathBuf,
    pub token: String,
    pub repo: String,
    pub port: u16,
    pub theme: String,
    pub close_to_tray: bool,
    pub show_hud: bool,
}

#[derive(Clone)]
pub struct Inbox {
    msgs: Arc<Mutex<Vec<Msg>>>,
    waker: Waker,
}

impl Inbox {
    pub fn new(waker: Waker) -> Inbox {
        Inbox {
            msgs: Arc::default(),
            waker,
        }
    }
    pub fn push(&self, m: Msg) {
        if let Ok(mut v) = self.msgs.lock() {
            v.push(m);
        }
        (self.waker)();
    }
    pub fn drain(&self) -> Vec<Msg> {
        self.msgs
            .lock()
            .map(|mut v| std::mem::take(&mut *v))
            .unwrap_or_default()
    }
}

pub const DEFAULT_REPO: &str = "azatakmyradov/openscribe";

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("OPENSCRIBE_DATA") {
        return PathBuf::from(d);
    }
    rune::dirs::AppDirs::new("openscribe")
        .map_or_else(|| PathBuf::from(".openscribe"), |d| d.data().to_path_buf())
}

fn exports_dir(data: &Path) -> PathBuf {
    let docs = rune::dirs::home().map(|h| h.join("Documents"));
    match docs.filter(|d| d.is_dir()) {
        Some(d) => d.join("OpenScribe"),
        None => data.join("exports"),
    }
}

pub fn start(data: PathBuf, inbox: Inbox) -> (Sender<Cmd>, Option<JoinHandle<()>>) {
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new()
        .name("openscribe-store".into())
        .spawn(move || run(data, inbox, rx));
    if let Err(e) = &spawned {
        eprintln!("openscribe: can't start the store thread: {e}");
    }
    (tx, spawned.ok())
}

pub fn open(data: &Path) -> Result<(Store, Ready), String> {
    let store = Store::open(data)?;
    let lib = store.load()?;
    if let Err(e) = store.sweep_media(&lib) {
        eprintln!("openscribe: couldn't tidy the media folder: {e}");
    }
    let token = match store.setting("token") {
        Some(t) => t,
        None => {
            let t = capture::new_token();
            store.set_setting("token", &t)?;
            t
        }
    };
    let port = store
        .setting("port")
        .and_then(|p| p.parse().ok())
        .unwrap_or(capture::DEFAULT_PORT);
    let repo = store.setting("repo").unwrap_or_else(|| DEFAULT_REPO.into());
    let theme = store.setting("theme").unwrap_or_default();
    let on = |key: &str| store.setting(key).is_none_or(|v| v != "off");
    let (close_to_tray, show_hud) = (on("close_to_tray"), on("show_hud"));
    let ready = Ready {
        lib,
        media: store.media_dir().to_path_buf(),
        exports: exports_dir(data),
        data: data.to_path_buf(),
        token,
        repo,
        port,
        theme,
        close_to_tray,
        show_hud,
    };
    Ok((store, ready))
}

fn listen(
    port: u16,
    token: &str,
    media: &Path,
    sessions: &Arc<Sessions>,
    inbox: &Inbox,
) -> Option<CaptureServer> {
    let events = inbox.clone();
    match capture::serve(
        port,
        token.to_string(),
        media.to_path_buf(),
        sessions.clone(),
        move |c| events.push(Msg::Capture(c)),
    ) {
        Ok(server) => {
            inbox.push(Msg::Listening(Ok(server.port())));
            Some(server)
        }
        Err(e) => {
            inbox.push(Msg::Listening(Err(e)));
            None
        }
    }
}

fn run(data: PathBuf, inbox: Inbox, rx: Receiver<Cmd>) {
    let (store, ready) = match open(&data) {
        Ok(v) => v,
        Err(e) => {
            return inbox.push(Msg::Error(format!(
                "Couldn't open the library at {}: {e}",
                data.display()
            )));
        }
    };
    let (token, media, exports, port) = (
        ready.token.clone(),
        ready.media.clone(),
        ready.exports.clone(),
        ready.port,
    );
    inbox.push(Msg::Ready(Box::new(ready)));
    let sessions = Arc::new(Sessions::default());
    let mut server = listen(port, &token, &media, &sessions, &inbox);
    let mut desktop: Option<desktop::Session> = None;
    let report = |r: Result<(), String>| {
        if let Err(e) = r {
            inbox.push(Msg::Error(e));
        }
    };
    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::SaveGuide(g) => report(store.save_guide(&g)),
            Cmd::DeleteGuide(id) => report(store.delete_guide(&id)),
            Cmd::SaveSop(s) => report(store.save_sop(&s)),
            Cmd::DeleteSop(id) => report(store.delete_sop(&id)),
            Cmd::SaveFeedback(f) => report(store.save_feedback(&f)),
            Cmd::DeleteFeedback(id) => report(store.delete_feedback(&id)),
            Cmd::Setting(k, v) => report(store.set_setting(k, &v)),
            Cmd::ExportGuide(g, f) => {
                inbox.push(Msg::Exported(export::export_guide(&g, &media, &exports, f)))
            }
            Cmd::ExportSop(lib, s, f) => inbox.push(Msg::Exported(export::export_sop(
                &lib, &s, &media, &exports, f,
            ))),
            Cmd::Import { guide, files } => {
                let (steps, failed) = import(&media, &files);
                inbox.push(Msg::Imported {
                    guide,
                    steps,
                    failed,
                });
            }
            Cmd::Listen(port) if server.as_ref().is_some_and(|s| s.port() == port) => {
                inbox.push(Msg::Listening(Ok(port)))
            }
            Cmd::Listen(port) => {
                drop(server.take());
                server = listen(port, &token, &media, &sessions, &inbox);
            }
            Cmd::Record if desktop.is_none() => match desktop::start(&media, &sessions, &inbox) {
                Ok(session) => {
                    inbox.push(Msg::Desktop(Desktop::Recording {
                        guide: session.guide.clone(),
                        paused: false,
                    }));
                    desktop = Some(session);
                }
                Err(e) => {
                    inbox.push(Msg::Desktop(Desktop::Idle));
                    inbox.push(Msg::Error(e));
                }
            },
            Cmd::Record => {}
            Cmd::Pause(paused) => {
                if let Some(session) = &desktop {
                    if paused {
                        sessions.set_paused(true);
                    }
                    let acknowledged = session.set_paused(paused);
                    if !paused && acknowledged {
                        sessions.set_paused(false);
                    }
                    if acknowledged {
                        inbox.push(Msg::Desktop(Desktop::Recording {
                            guide: session.guide.clone(),
                            paused,
                        }));
                    } else {
                        inbox.push(Msg::Error(format!("Desktop capture stopped responding, so recording couldn't {}. Stop and start again.", if paused { "pause" } else { "resume" })));
                    }
                }
            }
            Cmd::Shutdown(done) => {
                if let Some(session) = desktop.take() {
                    desktop::stop(session, &sessions, &inbox);
                }
                drop(server.take());
                let _ = done.send(());
            }
            Cmd::StopRecording => {
                if let Some(session) = desktop.take() {
                    desktop::stop(session, &sessions, &inbox);
                }
                inbox.push(Msg::Desktop(Desktop::Idle));
            }
        }
    }
    if let Some(session) = desktop.take() {
        desktop::stop(session, &sessions, &inbox);
    }
}

pub fn import(media: &Path, files: &[PathBuf]) -> (Vec<Step>, usize) {
    let mut files: Vec<&PathBuf> = files.iter().collect();
    files.sort();
    let mut steps = Vec::new();
    let mut failed = 0;
    for f in files {
        let ext = f
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let kind = match ext.as_deref() {
            Some("png") => Some("png"),
            Some("jpg" | "jpeg") => Some("jpg"),
            _ => None,
        };
        let stored = kind.and_then(|ext| {
            let bytes = std::fs::read(f).ok()?;
            image::guess_format(&bytes)
                .ok()
                .filter(|g| matches!(g, image::ImageFormat::Png | image::ImageFormat::Jpeg))?;
            put_media(media, &bytes, ext).ok()
        });
        match stored {
            Some(name) => {
                let label = f
                    .file_stem()
                    .map(|s| s.to_string_lossy().replace(['-', '_'], " "))
                    .unwrap_or_default();
                let mut step = Step::new(StepKind::Action, format!("Describe this step ({label})"));
                step.image = Some(name);
                steps.push(step);
            }
            None => failed += 1,
        }
    }
    (steps, failed)
}
