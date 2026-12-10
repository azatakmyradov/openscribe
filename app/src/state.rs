use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use openscribe_core::capture::Capture;
use openscribe_core::export::Format;
use openscribe_core::feedback;
use openscribe_core::model::{
    FeedbackKind, Guide, Id, Library, MediaName, Rect, Section, SectionBody, Sop, SopStatus, Step,
    StepKind, now,
};
use openscribe_core::sop::{self, Template};
use openscribe_native::Permission;
use rune::{Image, ImageCache, Pixels, TextEdit, Tx};
use rune_kit::shell::PaneState;

use crate::worker::{Cmd, Desktop, Inbox, Msg, Ready};

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Guides,
    Guide(Id),
    Sops,
    Sop(Id),
    Feedback,
    Settings,
}

impl Screen {
    pub fn name(&self) -> &'static str {
        match self {
            Screen::Guides => "Guides",
            Screen::Guide(_) => "Guide editor",
            Screen::Sops => "SOPs",
            Screen::Sop(_) => "SOP editor",
            Screen::Feedback => "Feedback",
            Screen::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meta {
    Code,
    Owner,
    Department,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    GuideTitle,
    GuideDescription,
    Step(Id),
    SopTitle,
    SopMeta(Meta),
    SectionTitle(Id),
    SectionBody(Id),
}

pub struct Editing {
    pub owner: Id,
    pub field: Field,
    pub edit: TextEdit,
}

pub struct Report {
    pub kind: FeedbackKind,
    pub title: TextEdit,
    pub body: TextEdit,
    pub diagnostics: bool,
    pub tried: bool,
}

pub struct NewSop {
    pub template: Template,
    pub title: TextEdit,
    pub guides: Vec<Id>,
    pub tried: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    DeleteGuide(Id),
    DeleteSop(Id),
}

pub enum Modal {
    Report(Box<Report>),
    NewSop(Box<NewSop>),
    Confirm(Confirm),
    AddGuides {
        sop: Id,
        section: Id,
        picked: Vec<Id>,
    },
    Connect,
    Permissions,
    Shortcuts,
}

pub struct Session {
    pub started: Instant,
    pub paused_since: Option<Instant>,
    pub paused_total: Duration,
    pub last_step: Option<String>,
}

impl Session {
    pub fn new() -> Session {
        Session {
            started: Instant::now(),
            paused_since: None,
            paused_total: Duration::ZERO,
            last_step: None,
        }
    }

    pub fn elapsed(&self) -> Duration {
        let now = Instant::now();
        let paused = self.paused_total
            + self
                .paused_since
                .map_or(Duration::ZERO, |p| now.saturating_duration_since(p));
        now.saturating_duration_since(self.started)
            .saturating_sub(paused)
    }

    pub fn set_paused(&mut self, paused: bool) {
        match (paused, self.paused_since) {
            (true, None) => self.paused_since = Some(Instant::now()),
            (false, Some(since)) => {
                self.paused_total += Instant::now().saturating_duration_since(since);
                self.paused_since = None;
            }
            _ => {}
        }
    }
}

pub fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

pub struct Notice {
    pub title: String,
    pub detail: Option<String>,
    pub path: Option<PathBuf>,
    pub error: bool,
    pub until: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Server {
    Starting,
    Listening(u16),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemePref {
    System,
    Light,
    Dark,
}

pub struct App {
    pub screen: Screen,
    pub history: Vec<Screen>,
    pub lib: Library,
    pub loaded: bool,
    pub media: PathBuf,
    pub exports: PathBuf,
    pub data: PathBuf,
    pub token: String,
    pub repo: TextEdit,
    pub port: TextEdit,
    pub server: Server,
    pub search: TextEdit,
    pub sop_search: TextEdit,
    pub editing: Option<Editing>,
    pub modal: Option<Modal>,
    pub menu: Option<String>,
    pub notice: Option<Notice>,
    pub redacting_step: Option<Id>,
    pub drawing: Option<(Id, Rect)>,
    pub sidebar: PaneState,
    pub theme: ThemePref,
    pub token_shown: bool,
    pub clock: f64,
    pub wall: i64,
    pub images: RefCell<HashMap<String, Image>>,
    pub images_ready: usize,
    pub cache: Option<ImageCache>,
    pub inbox: Option<Inbox>,
    pub worker: Option<Sender<Cmd>>,
    pub worker_thread: Option<JoinHandle<()>>,
    pub desktop: Desktop,
    pub desktop_supported: bool,
    pub permissions_needed: bool,
    pub permissions: Permissions,
    pub session: Option<Session>,
    pub hud_second: u64,
    pub close_to_tray: bool,
    pub show_hud: bool,
    pub island_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permissions {
    pub accessibility: bool,
    pub screen_recording: bool,
}

impl Permissions {
    pub fn check() -> Permissions {
        Permissions {
            accessibility: openscribe_native::granted(Permission::Accessibility),
            screen_recording: openscribe_native::granted(Permission::ScreenRecording),
        }
    }

    pub fn all(self) -> bool {
        self.accessibility && self.screen_recording
    }
}

pub const NOTICE_SECS: f64 = 5.0;

pub fn init() -> App {
    App {
        screen: Screen::Guides,
        history: Vec::new(),
        lib: Library::default(),
        loaded: false,
        media: PathBuf::new(),
        exports: PathBuf::new(),
        data: PathBuf::new(),
        token: String::new(),
        repo: TextEdit::new(crate::worker::DEFAULT_REPO),
        port: TextEdit::new(openscribe_core::capture::DEFAULT_PORT.to_string()),
        server: Server::Starting,
        search: TextEdit::new(""),
        sop_search: TextEdit::new(""),
        editing: None,
        modal: None,
        menu: None,
        notice: None,
        redacting_step: None,
        drawing: None,
        sidebar: PaneState::new(248.0).range(200.0, 360.0),
        theme: ThemePref::System,
        token_shown: false,
        clock: 0.0,
        wall: now(),
        images: RefCell::default(),
        images_ready: 0,
        cache: None,
        inbox: None,
        worker: None,
        worker_thread: None,
        desktop: Desktop::Idle,
        desktop_supported: openscribe_native::SUPPORTED,
        permissions_needed: cfg!(target_os = "macos"),
        permissions: Permissions {
            accessibility: false,
            screen_recording: false,
        },
        session: None,
        hud_second: 0,
        close_to_tray: true,
        show_hud: true,
        island_open: false,
    }
}

impl App {
    pub fn send(&self, cmd: Cmd) {
        if let Some(w) = &self.worker {
            let _ = w.send(cmd);
        }
    }

    pub fn dark(&self, system: bool) -> bool {
        match self.theme {
            ThemePref::System => system,
            ThemePref::Light => false,
            ThemePref::Dark => true,
        }
    }

    pub fn pixels(&self, name: &MediaName) -> Option<(Pixels, Option<[u32; 2]>)> {
        let cache = self.cache.as_ref()?;
        let mut images = self.images.borrow_mut();
        let img = images
            .entry(name.to_string())
            .or_insert_with(|| cache.file_scaled(self.media.join(name), 1280.0, 1.0));
        Some((img.pixels().clone(), img.size()))
    }

    pub fn apply_ready(&mut self, r: Ready) {
        self.lib = r.lib;
        self.media = r.media;
        self.exports = r.exports;
        self.data = r.data;
        self.token = r.token;
        self.repo = TextEdit::new(r.repo);
        self.port = TextEdit::new(r.port.to_string());
        self.theme = match r.theme.as_str() {
            "light" => ThemePref::Light,
            "dark" => ThemePref::Dark,
            _ => ThemePref::System,
        };
        self.close_to_tray = r.close_to_tray;
        self.show_hud = r.show_hud;
        self.loaded = true;
        let interrupted: Vec<Id> = self
            .lib
            .guides
            .iter()
            .filter(|g| g.recording)
            .map(|g| g.id.clone())
            .collect();
        for id in interrupted {
            self.update_guide(&id, |g| g.recording = false);
        }
    }

    pub fn recording(&self) -> Option<(&Id, bool)> {
        match &self.desktop {
            Desktop::Recording { guide, paused } => Some((guide, *paused)),
            Desktop::Idle => None,
        }
    }

    pub fn start_recording(&mut self, tx: &mut Tx) {
        self.menu = None;
        self.island_open = false;
        if self.recording().is_some() {
            return;
        }
        if !self.desktop_supported {
            self.modal = Some(Modal::Connect);
            return;
        }
        if self.permissions_needed {
            self.permissions = Permissions::check();
        }
        if self.permissions_needed && !self.permissions.all() {
            self.modal = Some(Modal::Permissions);
            crate::shell::show_main();
            return;
        }
        self.modal = None;
        self.commit_edit();
        self.send(Cmd::Record);
        if !crate::shell::tuck_main() {
            tx.minimize();
        }
    }

    pub fn toggle_recording(&mut self, tx: &mut Tx) {
        if self.recording().is_some() {
            self.stop_recording(tx)
        } else {
            self.start_recording(tx)
        }
    }

    pub fn toggle_pause(&mut self) {
        if let Some((_, paused)) = self.recording() {
            self.send(Cmd::Pause(!paused));
        }
    }

    pub fn stop_recording(&mut self, tx: &mut Tx) {
        let Some((guide, _)) = self.recording() else {
            return;
        };
        let guide = guide.clone();
        self.send(Cmd::StopRecording);
        self.modal = None;
        self.go(Screen::Guide(guide));
        if !crate::shell::show_main()
            && let Some(key) = tx.window_key().map(str::to_owned)
        {
            tx.focus_window(key);
        }
    }

    fn track_session(&mut self, next: &Desktop) {
        match (&self.desktop, next) {
            (Desktop::Idle, Desktop::Recording { paused, .. }) => {
                let mut session = Session::new();
                session.set_paused(*paused);
                self.session = Some(session);
                self.hud_second = 0;
            }
            (Desktop::Recording { .. }, Desktop::Recording { paused, .. }) => {
                if let Some(session) = &mut self.session {
                    session.set_paused(*paused);
                }
            }
            (_, Desktop::Idle) => self.session = None,
        }
    }

    pub fn allow(&mut self, p: Permission) {
        openscribe_native::request(p);
        openscribe_native::open_settings(p);
    }

    pub fn shut_down(&mut self) {
        let (done, stopped) = std::sync::mpsc::channel();
        self.send(Cmd::Shutdown(done));
        let _ = stopped.recv();
        self.poll_inbox();
        self.commit_edit();
        self.worker = None;
        if let Some(t) = self.worker_thread.take() {
            let _ = t.join();
        }
    }

    pub fn go(&mut self, screen: Screen) {
        if self.screen == screen {
            return;
        }
        self.commit_edit();
        self.menu = None;
        self.redacting_step = None;
        let from = std::mem::replace(&mut self.screen, screen);
        self.history.push(from);
        if self.history.len() > 50 {
            self.history.remove(0);
        }
    }

    pub fn back(&mut self) {
        self.commit_edit();
        self.menu = None;
        self.redacting_step = None;
        while let Some(prev) = self.history.pop() {
            let exists = match &prev {
                Screen::Guide(id) => self.lib.guide(id).is_some(),
                Screen::Sop(id) => self.lib.sop(id).is_some(),
                _ => true,
            };
            if exists {
                self.screen = prev;
                return;
            }
        }
        self.screen = Screen::Guides;
    }

    pub fn toggle_menu(&mut self, key: &str) {
        self.menu = if self.menu.as_deref() == Some(key) {
            None
        } else {
            Some(key.to_string())
        };
    }

    pub fn notify(&mut self, title: impl Into<String>, detail: Option<String>) {
        self.notice = Some(Notice {
            title: title.into(),
            detail,
            path: None,
            error: false,
            until: self.clock + NOTICE_SECS,
        });
    }

    pub fn fail(&mut self, title: impl Into<String>, detail: impl Into<String>) {
        self.notice = Some(Notice {
            title: title.into(),
            detail: Some(detail.into()),
            path: None,
            error: true,
            until: self.clock + NOTICE_SECS * 2.0,
        });
    }

    pub fn update_guide(&mut self, id: &str, f: impl FnOnce(&mut Guide)) {
        let Some(g) = self.lib.guide_mut(id) else {
            return;
        };
        let before = g.clone();
        f(g);
        if *g == before {
            return;
        }
        g.updated = now();
        let g = g.clone();
        self.send(Cmd::SaveGuide(g));
        let approved: Vec<Id> = self
            .lib
            .sops_using(id)
            .into_iter()
            .filter(|s| s.status == SopStatus::Approved)
            .map(|s| s.id.clone())
            .collect();
        for sid in &approved {
            self.update_sop(sid, |s| sop::set_status(s, SopStatus::Draft));
        }
        if !approved.is_empty() {
            self.notify(
                "Back to draft",
                Some("An approved SOP uses this guide, so it needs approving again.".into()),
            );
        }
    }

    pub fn new_guide(&mut self) {
        let mut g = Guide::new("Untitled guide");
        g.steps
            .push(Step::new(StepKind::Action, "Describe the first step"));
        let id = g.id.clone();
        self.lib.guides.insert(0, g.clone());
        self.send(Cmd::SaveGuide(g));
        self.go(Screen::Guide(id));
        self.focus_field(Field::GuideTitle);
        if let Some(e) = &mut self.editing {
            e.edit.anchor = 0;
        }
    }

    pub fn duplicate_guide(&mut self, id: &str) {
        let Some(mut g) = self.lib.guide(id).cloned() else {
            return;
        };
        g.id = openscribe_core::model::new_id();
        g.title = format!("{} (copy)", g.title);
        g.recording = false;
        for s in &mut g.steps {
            s.id = openscribe_core::model::new_id();
        }
        g.created = now();
        g.updated = g.created;
        let new = g.id.clone();
        self.lib.guides.insert(0, g.clone());
        self.send(Cmd::SaveGuide(g));
        self.go(Screen::Guide(new));
        self.notify("Guide duplicated", None);
    }

    pub fn delete_guide(&mut self, id: &str) {
        let Some(pos) = self.lib.guides.iter().position(|g| g.id == id) else {
            return;
        };
        let g = self.lib.guides.remove(pos);
        let using: Vec<Id> = self
            .lib
            .sops_using(id)
            .into_iter()
            .map(|s| s.id.clone())
            .collect();
        for sop in using {
            self.update_sop(&sop, |s| {
                for sec in &mut s.sections {
                    if let SectionBody::Guides(ids) = &mut sec.body {
                        ids.retain(|x| x != id);
                    }
                }
            });
        }
        self.send(Cmd::DeleteGuide(g.id));
        if matches!(&self.screen, Screen::Guide(x) if x == id) {
            self.back();
        }
        self.notify(format!("Deleted “{}”", g.title), None);
    }

    fn discard_empty(&mut self, id: &str) {
        self.delete_guide(id);
        self.notify(
            "Nothing was recorded",
            Some("No clicks were captured, so no guide was saved.".into()),
        );
    }

    pub fn add_step(&mut self, guide: &str, after: Option<usize>, kind: StepKind) {
        let text = match kind {
            StepKind::Action => "Describe this step",
            StepKind::Tip => "Add a helpful tip",
            StepKind::Alert => "Call out something important",
            StepKind::Heading => "Section heading",
        };
        let step = Step::new(kind, text);
        let sid = step.id.clone();
        self.update_guide(guide, |g| {
            let at = after.map_or(g.steps.len(), |i| (i + 1).min(g.steps.len()));
            g.steps.insert(at, step);
        });
        self.focus_field(Field::Step(sid));
    }

    pub fn move_step(&mut self, guide: &str, index: usize, up: bool) {
        self.update_guide(guide, |g| {
            let to = if up {
                index.checked_sub(1)
            } else {
                Some(index + 1)
            };
            if let Some(to) = to.filter(|&t| t < g.steps.len()) {
                g.steps.swap(index, to);
            }
        });
    }

    pub fn delete_step(&mut self, guide: &str, step: &str) {
        self.update_guide(guide, |g| g.steps.retain(|s| s.id != step));
        if self.redacting_step.as_deref() == Some(step) {
            self.redacting_step = None;
        }
    }

    pub fn add_redaction(&mut self, guide: &str, step: &str, r: Rect) {
        if r.is_empty() {
            return;
        }
        self.update_guide(guide, |g| {
            if let Some(s) = g.steps.iter_mut().find(|s| s.id == step) {
                s.redactions.push(r.clamped());
            }
        });
    }

    pub fn clear_redactions(&mut self, guide: &str, step: &str) {
        self.update_guide(guide, |g| {
            if let Some(s) = g.steps.iter_mut().find(|s| s.id == step) {
                s.redactions.clear();
            }
        });
    }

    pub fn still_recording(&mut self, guides: &[Id]) -> bool {
        let busy = guides
            .iter()
            .any(|g| self.lib.guide(g).is_some_and(|g| g.recording));
        if busy {
            self.menu = None;
            self.notify(
                "Still recording",
                Some(
                    "Stop the recording and wait a moment for its last steps, then try again."
                        .into(),
                ),
            );
        }
        busy
    }

    pub fn export_guide(&mut self, id: &str, format: Format) {
        if self.still_recording(&[id.to_string()]) {
            return;
        }
        if let Some(g) = self.lib.guide(id).cloned() {
            self.send(Cmd::ExportGuide(g, format));
            self.notify(format!("Exporting {}…", format.label()), None);
        }
    }

    pub fn update_sop(&mut self, id: &str, f: impl FnOnce(&mut Sop)) {
        let Some(s) = self.lib.sop_mut(id) else {
            return;
        };
        let before = s.clone();
        f(s);
        if *s == before {
            return;
        }
        let reopened = before.status == SopStatus::Approved && s.status == SopStatus::Approved;
        if reopened {
            sop::set_status(s, SopStatus::Draft);
        }
        s.updated = now();
        let s = s.clone();
        self.send(Cmd::SaveSop(s));
        if reopened {
            self.notify("Back to draft", Some("Approved SOPs change through a new version. Approve it again when you're done.".into()));
        }
    }

    pub fn open_new_sop(&mut self, guides: Vec<Id>) {
        let title = match guides.as_slice() {
            [one] => self
                .lib
                .guide(one)
                .map(|g| g.title.clone())
                .unwrap_or_default(),
            _ => String::new(),
        };
        let mut t = TextEdit::new(title);
        t.anchor = 0;
        t.focused = true;
        self.menu = None;
        self.modal = Some(Modal::NewSop(Box::new(NewSop {
            template: Template::Standard,
            title: t,
            guides,
            tried: false,
        })));
    }

    pub fn create_sop(&mut self) {
        let Some(Modal::NewSop(n)) = &mut self.modal else {
            return;
        };
        let title = n.title.text.trim().to_string();
        if title.is_empty() {
            n.tried = true;
            return;
        }
        let sop = sop::from_template(n.template, &title, &n.guides);
        let id = sop.id.clone();
        self.modal = None;
        self.lib.sops.insert(0, sop.clone());
        self.send(Cmd::SaveSop(sop));
        self.go(Screen::Sop(id));
    }

    pub fn delete_sop(&mut self, id: &str) {
        let Some(pos) = self.lib.sops.iter().position(|s| s.id == id) else {
            return;
        };
        let s = self.lib.sops.remove(pos);
        self.send(Cmd::DeleteSop(s.id));
        if matches!(&self.screen, Screen::Sop(x) if x == id) {
            self.back();
        }
        self.notify(format!("Deleted “{}”", s.title), None);
    }

    pub fn set_sop_status(&mut self, id: &str, status: SopStatus) {
        self.update_sop(id, |s| sop::set_status(s, status));
        self.menu = None;
        self.notify(format!("Marked as {}", status.label().to_lowercase()), None);
    }

    pub fn add_section(&mut self, id: &str) {
        let mut new = None;
        self.update_sop(id, |s| new = Some(sop::add_text_section(s, "New section")));
        if let Some(sec) = new {
            self.focus_field(Field::SectionTitle(sec));
        }
    }

    pub fn delete_section(&mut self, id: &str, section: &str) {
        self.update_sop(id, |s| s.sections.retain(|x| x.id != section));
    }

    pub fn add_procedure(&mut self, id: &str) {
        self.update_sop(id, |s| s.sections.push(Section::procedure(Vec::new())));
    }

    pub fn move_section(&mut self, id: &str, index: usize, up: bool) {
        self.update_sop(id, |s| sop::move_section(s, index, up));
    }

    pub fn set_section_guides(&mut self, id: &str, section: &str, guides: Vec<Id>) {
        self.update_sop(id, |s| {
            if let Some(sec) = s.sections.iter_mut().find(|x| x.id == section) {
                sec.body = SectionBody::Guides(guides);
            }
        });
    }

    pub fn export_sop(&mut self, id: &str, format: Format) {
        let used: Vec<Id> = self
            .lib
            .sop(id)
            .map(|s| s.guide_ids().cloned().collect())
            .unwrap_or_default();
        if self.still_recording(&used) {
            return;
        }
        if let Some(s) = self.lib.sop(id).cloned() {
            let lib = Library {
                guides: s
                    .guide_ids()
                    .filter_map(|g| self.lib.guide(g).cloned())
                    .collect(),
                ..Library::default()
            };
            self.send(Cmd::ExportSop(lib, s, format));
            self.notify(format!("Exporting {}…", format.label()), None);
        }
    }

    pub fn open_report(&mut self, kind: FeedbackKind) {
        self.commit_edit();
        self.menu = None;
        let mut title = TextEdit::new("");
        title.focused = true;
        self.modal = Some(Modal::Report(Box::new(Report {
            kind,
            title,
            body: TextEdit::new(""),
            diagnostics: true,
            tried: false,
        })));
    }

    pub fn server_summary(&self) -> String {
        match &self.server {
            Server::Starting => "starting".into(),
            Server::Listening(p) => format!("listening on 127.0.0.1:{p}"),
            Server::Failed(e) => format!("failed: {e}"),
        }
    }

    pub fn submit_report(&mut self) {
        let screen = self.screen.name();
        let diag = feedback::diagnostics(
            screen,
            self.lib.guides.len(),
            self.lib.sops.len(),
            &self.server_summary(),
        );
        let Some(Modal::Report(r)) = &mut self.modal else {
            return;
        };
        if r.title.text.trim().is_empty() {
            r.tried = true;
            return;
        }
        let f = feedback::new(
            r.kind,
            &r.title.text,
            &r.body.text,
            screen,
            r.diagnostics.then_some(diag),
        );
        self.modal = None;
        self.lib.feedback.insert(0, f.clone());
        self.send(Cmd::SaveFeedback(f));
        self.notify(
            "Thanks — your report is saved",
            Some("Find it under Feedback, where you can send it to GitHub.".into()),
        );
    }

    pub fn issue_url(&self, id: &str) -> Option<String> {
        let f = self.lib.feedback.iter().find(|f| f.id == id)?;
        feedback::github_issue_url(&self.repo.text, f)
    }

    pub fn set_resolved(&mut self, id: &str, resolved: bool) {
        if let Some(f) = self.lib.feedback.iter_mut().find(|f| f.id == id) {
            f.resolved = resolved;
            let f = f.clone();
            self.send(Cmd::SaveFeedback(f));
        }
    }

    pub fn delete_feedback(&mut self, id: &str) {
        self.lib.feedback.retain(|f| f.id != id);
        self.send(Cmd::DeleteFeedback(id.to_string()));
    }

    fn field_text(&self, owner: &str, field: &Field) -> Option<String> {
        match field {
            Field::GuideTitle => self.lib.guide(owner).map(|g| g.title.clone()),
            Field::GuideDescription => self.lib.guide(owner).map(|g| g.description.clone()),
            Field::Step(id) => self
                .lib
                .guide(owner)?
                .steps
                .iter()
                .find(|s| &s.id == id)
                .map(|s| s.text.clone()),
            Field::SopTitle => self.lib.sop(owner).map(|s| s.title.clone()),
            Field::SopMeta(m) => self.lib.sop(owner).map(|s| match m {
                Meta::Code => s.code.clone(),
                Meta::Owner => s.owner.clone(),
                Meta::Department => s.department.clone(),
            }),
            Field::SectionTitle(id) => self
                .lib
                .sop(owner)?
                .sections
                .iter()
                .find(|x| &x.id == id)
                .map(|x| x.title.clone()),
            Field::SectionBody(id) => self
                .lib
                .sop(owner)?
                .sections
                .iter()
                .find(|x| &x.id == id)
                .and_then(|x| match &x.body {
                    SectionBody::Text(t) => Some(t.clone()),
                    SectionBody::Guides(_) => None,
                }),
        }
    }

    pub fn current_owner(&self) -> Option<Id> {
        match &self.screen {
            Screen::Guide(id) | Screen::Sop(id) => Some(id.clone()),
            _ => None,
        }
    }

    pub fn focus_field(&mut self, field: Field) {
        let Some(owner) = self.current_owner() else {
            return;
        };
        if self
            .editing
            .as_ref()
            .is_some_and(|e| e.field == field && e.owner == owner)
        {
            return;
        }
        self.commit_edit();
        let Some(text) = self.field_text(&owner, &field) else {
            return;
        };
        let mut edit = TextEdit::new(text);
        edit.focused = true;
        self.editing = Some(Editing { owner, field, edit });
    }

    pub fn is_editing(&self, field: &Field) -> bool {
        self.editing.as_ref().is_some_and(|e| {
            &e.field == field && self.current_owner().as_deref() == Some(e.owner.as_str())
        })
    }

    pub fn cancel_edit(&mut self) {
        self.editing = None;
    }

    pub fn commit_edit(&mut self) {
        let Some(Editing { owner, field, edit }) = self.editing.take() else {
            return;
        };
        if self.field_text(&owner, &field).as_deref() == Some(edit.text.as_str()) {
            return;
        }
        let text = edit.text.clone();
        let trimmed = text.trim().to_string();
        match field {
            Field::GuideTitle => self.update_guide(&owner, |g| {
                g.title = if trimmed.is_empty() {
                    "Untitled guide".into()
                } else {
                    trimmed
                }
            }),
            Field::GuideDescription => self.update_guide(&owner, |g| g.description = trimmed),
            Field::Step(id) => self.update_guide(&owner, |g| {
                if let Some(s) = g.steps.iter_mut().find(|s| s.id == id) {
                    s.text = trimmed;
                }
            }),
            Field::SopTitle => self.update_sop(&owner, |s| {
                s.title = if trimmed.is_empty() {
                    "Untitled SOP".into()
                } else {
                    trimmed
                }
            }),
            Field::SopMeta(m) => self.update_sop(&owner, |s| match m {
                Meta::Code => s.code = trimmed,
                Meta::Owner => s.owner = trimmed,
                Meta::Department => s.department = trimmed,
            }),
            Field::SectionTitle(id) => self.update_sop(&owner, |s| {
                if let Some(x) = s.sections.iter_mut().find(|x| x.id == id) {
                    x.title = if trimmed.is_empty() {
                        "Untitled section".into()
                    } else {
                        trimmed
                    };
                }
            }),
            Field::SectionBody(id) => self.update_sop(&owner, |s| {
                if let Some(x) = s.sections.iter_mut().find(|x| x.id == id) {
                    x.body = SectionBody::Text(text.trim_end().to_string());
                }
            }),
        }
    }

    pub fn set_close_to_tray(&mut self, on: bool) {
        self.close_to_tray = on;
        self.send(Cmd::Setting(
            "close_to_tray",
            if on { "on" } else { "off" }.into(),
        ));
    }

    pub fn set_show_hud(&mut self, on: bool) {
        self.show_hud = on;
        self.send(Cmd::Setting(
            "show_hud",
            if on { "on" } else { "off" }.into(),
        ));
    }

    pub fn set_theme(&mut self, t: ThemePref) {
        self.theme = t;
        let v = match t {
            ThemePref::System => "system",
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
        };
        self.send(Cmd::Setting("theme", v.into()));
    }

    pub fn save_repo(&mut self) {
        let repo = self.repo.text.trim().to_string();
        if feedback::parse_repo(&repo).is_some() {
            self.send(Cmd::Setting("repo", repo));
            self.notify("Issue repository saved", None);
        } else {
            self.fail(
                "That isn't a GitHub repository",
                "Use the form owner/name, like octocat/hello-world.",
            );
        }
    }

    pub fn save_port(&mut self) {
        match self.port.text.trim().parse::<u16>() {
            Ok(p) if p >= 1024 => {
                self.send(Cmd::Setting("port", p.to_string()));
                self.send(Cmd::Listen(p));
                self.server = Server::Starting;
            }
            _ => self.fail(
                "Pick a port from 1024 to 65535",
                "Ports below 1024 need administrator rights.",
            ),
        }
    }

    pub fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Ready(r) => self.apply_ready(*r),
            Msg::Listening(Ok(p)) => self.server = Server::Listening(p),
            Msg::Listening(Err(e)) => self.server = Server::Failed(e),
            Msg::Capture(c) => self.capture(c),
            Msg::Exported(Ok(path)) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.notice = Some(Notice {
                    title: "Export ready".into(),
                    detail: Some(name),
                    path: Some(path),
                    error: false,
                    until: self.clock + NOTICE_SECS * 2.0,
                });
            }
            Msg::Exported(Err(e)) => self.fail("Export failed", e),
            Msg::Imported {
                guide,
                steps,
                failed,
            } => {
                let n = steps.len();
                self.update_guide(&guide, |g| g.steps.extend(steps));
                match (n, failed) {
                    (0, _) => self.fail(
                        "Nothing imported",
                        "Only PNG and JPEG screenshots can be added.",
                    ),
                    (n, 0) => self.notify(
                        format!("Added {n} step{}", if n == 1 { "" } else { "s" }),
                        None,
                    ),
                    (n, f) => self.notify(
                        format!("Added {n} steps"),
                        Some(format!("{f} file(s) weren't PNG or JPEG images.")),
                    ),
                }
            }
            Msg::Desktop(d) => {
                self.track_session(&d);
                self.desktop = d;
            }
            Msg::Retitle {
                guide,
                title,
                only_if,
            } => {
                if self.lib.guide(&guide).is_some_and(|g| g.title == only_if) {
                    self.update_guide(&guide, |g| g.title = title);
                }
            }
            Msg::Error(e) => self.fail("Something went wrong", e),
        }
    }

    fn capture(&mut self, c: Capture) {
        match c {
            Capture::Started(g) => {
                let id = g.id.clone();
                let title = g.title.clone();
                self.lib.guides.insert(0, g.clone());
                self.send(Cmd::SaveGuide(g));
                if !matches!(self.screen, Screen::Guide(_) | Screen::Sop(_))
                    || self.editing.is_none()
                {
                    self.go(Screen::Guide(id));
                }
                self.notify("Recording", Some(format!("Capturing “{title}”")));
            }
            Capture::Step { guide, step } => {
                let ours = self.recording().is_some_and(|(g, _)| *g == guide);
                if let Some(session) = self.session.as_mut().filter(|_| ours) {
                    session.last_step = Some(step.text.clone());
                }
                self.update_guide(&guide, |g| {
                    let at = step
                        .at
                        .and_then(|t| g.steps.iter().position(|s| s.at.is_some_and(|a| a > t)));
                    g.steps.insert(at.unwrap_or(g.steps.len()), step);
                });
            }
            Capture::Finished { guide } => {
                if self.lib.guide(&guide).is_some_and(|g| g.steps.is_empty()) {
                    self.discard_empty(&guide);
                    return;
                }
                let mut n = 0;
                self.update_guide(&guide, |g| {
                    g.recording = false;
                    n = g.action_count();
                });
                self.notify(
                    "Guide ready",
                    Some(format!(
                        "{n} steps captured. Review and edit them, then share."
                    )),
                );
            }
        }
    }

    pub fn poll_inbox(&mut self) -> bool {
        let Some(inbox) = &self.inbox else {
            return false;
        };
        let msgs = inbox.drain();
        let changed = !msgs.is_empty();
        for m in msgs {
            self.handle(m);
        }
        changed
    }
}
