use std::collections::HashMap;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(not(any(windows, target_os = "macos")))]
#[path = "unsupported.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(any(windows, target_os = "macos"))]
mod shot;

pub const SUPPORTED: bool = cfg!(any(windows, target_os = "macos"));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Other,
    Button,
    Link,
    CheckBox,
    Radio,
    Tab,
    MenuItem,
    ListItem,
    ComboBox,
    TextField,
    TextArea,
}

impl Role {
    pub fn is_text(self) -> bool {
        matches!(self, Role::TextField | Role::TextArea)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub role: Role,
    pub name: String,
    pub value: Option<String>,
    pub sensitive: bool,
    pub checked: Option<bool>,
    pub bounds: Option<Bounds>,
    pub pid: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Enter,
    Tab,
    Combo(String),
}

#[derive(Clone, Debug)]
pub enum Raw {
    Down { x: f64, y: f64, at: Instant },
    Key(Key, Instant),
    Pause(bool, Option<mpsc::Sender<()>>),
}

const STALE: Duration = Duration::from_secs(1);
const FOCUS_SETTLE: Duration = Duration::from_millis(120);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shot {
    pub jpeg: Vec<u8>,
    pub click: Option<(f32, f32)>,
    pub target: Option<[f32; 4]>,
    pub monitor: Bounds,
    pub masks: Vec<[f32; 4]>,
}

impl Shot {
    fn masked(mut self, protected: &[Bounds]) -> Shot {
        let m = self.monitor;
        if m.w <= 0.0 || m.h <= 0.0 {
            return self;
        }
        for b in protected {
            let (l, t) = (
                ((b.x - m.x) / m.w).clamp(0.0, 1.0),
                ((b.y - m.y) / m.h).clamp(0.0, 1.0),
            );
            let (r, bt) = (
                ((b.x + b.w - m.x) / m.w).clamp(0.0, 1.0),
                ((b.y + b.h - m.y) / m.h).clamp(0.0, 1.0),
            );
            if r > l && bt > t {
                self.masks
                    .push([l as f32, t as f32, (r - l) as f32, (bt - t) as f32]);
            }
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Click,
    Input,
    Key,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub at: u64,
    pub kind: Kind,
    pub element: Element,
    pub key: Option<String>,
    pub app: String,
    pub shot: Option<Shot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Accessibility,
    ScreenRecording,
}

pub fn granted(p: Permission) -> bool {
    platform::granted(p)
}

pub fn request(p: Permission) {
    platform::request(p);
}

pub fn open_settings(p: Permission) {
    platform::open_settings(p);
}

/// The camera housing cut into the top of a MacBook's built-in display, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    /// The display's frame, top-left origin, in the global point space displays share.
    pub screen: Bounds,
    /// The housing's left edge from the display's left edge.
    pub left: f64,
    pub width: f64,
    /// The housing's height, which is also the menu bar's on that display.
    pub height: f64,
}

/// The notched displays connected now. Empty off macOS, on Macs without a notch, and off the
/// main thread.
pub fn notches() -> Vec<Notch> {
    #[cfg(target_os = "macos")]
    return platform::notches();
    #[cfg(not(target_os = "macos"))]
    Vec::new()
}

const BROWSERS: [&str; 12] = [
    "google chrome",
    "chrome",
    "chromium",
    "microsoft edge",
    "msedge",
    "brave browser",
    "brave",
    "vivaldi",
    "opera",
    "arc",
    "google chrome canary",
    "chrome beta",
];

pub fn is_browser(app: &str) -> bool {
    let app = app.trim().to_lowercase();
    BROWSERS.contains(&app.as_str())
}

pub fn looks_sensitive(name: &str) -> bool {
    let name = name.to_lowercase();
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    [
        "pass",
        "secret",
        "token",
        "card",
        "cvc",
        "cvv",
        "ssn",
        "otp",
        "security",
        "one-time",
        "verification code",
    ]
    .iter()
    .any(|p| name.contains(p))
        || words.iter().any(|w| matches!(*w, "pin" | "iban" | "cvv2"))
}

fn guarded(mut element: Element) -> Element {
    if element.role.is_text() && looks_sensitive(&element.name) {
        element.sensitive = true;
    }
    if element.role == Role::TextField && element.value.as_deref().is_some_and(|v| v.contains('\n'))
    {
        element.role = Role::TextArea;
    }
    element
}

fn has_text(element: &Element) -> bool {
    element
        .value
        .as_deref()
        .is_some_and(|v| !v.trim().is_empty())
}

fn wall_ms(at: Instant) -> u64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    now.saturating_sub(at.elapsed().as_millis() as u64)
}

pub(crate) trait Backend {
    type Handle: Clone;
    fn element_at(&self, x: f64, y: f64) -> Option<(Element, Self::Handle)>;
    fn focused(&self) -> Option<(Element, Self::Handle)>;
    fn read(&self, handle: &Self::Handle) -> Option<Element>;
    fn app_name(&self, pid: u32) -> String;
    fn capture(&self, x: f64, y: f64, target: Option<Bounds>) -> Option<Shot>;
    fn owner_at(&self, _x: f64, _y: f64) -> Option<u32> {
        None
    }
}

pub type Skip = Box<dyn Fn(u32, &str) -> bool + Send>;

pub struct Recorder {
    tx: Option<mpsc::Sender<Raw>>,
    hook: Option<platform::Hook>,
    worker: Option<JoinHandle<()>>,
}

impl Recorder {
    pub fn start(
        skip: Skip,
        ignore: Vec<String>,
        sink: impl Fn(Action) + Send + 'static,
    ) -> Result<Recorder, String> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("openscribe-native".into())
            .spawn(move || match platform::Backend::new() {
                Ok(backend) => {
                    let _ = ready_tx.send(Ok(()));
                    Pipeline::new(&backend, skip, sink).ignoring(ignore).run(rx);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .map_err(|e| e.to_string())?;
        if let Err(e) = ready_rx
            .recv()
            .unwrap_or_else(|_| Err("desktop capture stopped while starting".into()))
        {
            let _ = worker.join();
            return Err(e);
        }
        let hook = match platform::Hook::start(tx.clone()) {
            Ok(h) => h,
            Err(e) => {
                drop(tx);
                let _ = worker.join();
                return Err(e);
            }
        };
        Ok(Recorder {
            tx: Some(tx),
            hook: Some(hook),
            worker: Some(worker),
        })
    }

    pub fn set_paused(&self, paused: bool) -> bool {
        let Some(tx) = &self.tx else { return false };
        let (ack, reached) = mpsc::channel();
        tx.send(Raw::Pause(paused, Some(ack))).is_ok() && reached.recv().is_ok()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.tx = None;
        self.hook = None;
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

struct Pipeline<'a, B: Backend, F: Fn(Action)> {
    backend: &'a B,
    skip: Skip,
    sink: F,
    own: u32,
    names: HashMap<u32, String>,
    editing: Option<(Element, B::Handle)>,
    scrubbed: bool,
    had_pause: bool,
    protected: Vec<(Option<Bounds>, B::Handle)>,
    paused_fields: Vec<B::Handle>,
    paused: bool,
    ignore: Vec<String>,
}

impl<'a, B: Backend, F: Fn(Action)> Pipeline<'a, B, F> {
    fn new(backend: &'a B, skip: Skip, sink: F) -> Self {
        Pipeline {
            backend,
            skip,
            sink,
            own: std::process::id(),
            names: HashMap::new(),
            editing: None,
            scrubbed: false,
            had_pause: false,
            protected: Vec::new(),
            paused_fields: Vec::new(),
            paused: false,
            ignore: Vec::new(),
        }
    }

    fn ignoring(mut self, ignore: Vec<String>) -> Self {
        self.ignore = ignore;
        self
    }

    fn baseline(&mut self, scrub: bool) {
        self.editing = self
            .backend
            .focused()
            .map(|(e, h)| (guarded(e), h))
            .filter(|(e, _)| e.role.is_text() && e.pid != self.own);
        self.scrubbed = scrub;
        if let Some((e, h)) = self.editing.clone()
            && (e.sensitive || (self.had_pause && has_text(&e)))
        {
            self.protect(&e, h);
        }
    }

    fn protect(&mut self, element: &Element, handle: B::Handle) {
        self.live_masks();
        let duplicate = element
            .bounds
            .is_some_and(|b| self.protected.iter().any(|(p, _)| *p == Some(b)));
        if !duplicate {
            self.protected.push((element.bounds, handle));
        }
    }

    fn touched_in_pause(&mut self, found: Option<(Element, B::Handle)>) {
        if let Some((e, h)) = found.map(|(e, h)| (guarded(e), h))
            && e.role.is_text()
            && e.pid != self.own
        {
            self.paused_fields.push(h);
        }
    }

    fn live_masks(&mut self) -> Vec<Bounds> {
        let backend = self.backend;
        let mut masks: Vec<Bounds> = Vec::new();
        self.protected
            .retain_mut(|(bounds, handle)| match backend.read(handle).map(guarded) {
                Some(e) if e.sensitive || has_text(&e) => {
                    *bounds = e.bounds;
                    if let Some(b) = e.bounds
                        && !masks.contains(&b)
                    {
                        masks.push(b);
                    }
                    true
                }
                _ => false,
            });
        masks
    }

    fn run(mut self, rx: mpsc::Receiver<Raw>) {
        self.baseline(true);
        for raw in rx {
            self.handle(raw);
        }
        self.flush(false, wall_ms(Instant::now()));
    }

    fn app(&mut self, pid: u32) -> String {
        let backend = self.backend;
        self.names
            .entry(pid)
            .or_insert_with(|| backend.app_name(pid))
            .clone()
    }

    fn allowed(&mut self, pid: u32) -> Option<String> {
        if pid == self.own {
            return None;
        }
        let app = self.app(pid);
        (!(self.skip)(pid, &app)).then_some(app)
    }

    fn handle(&mut self, raw: Raw) {
        match raw {
            Raw::Pause(paused, ack) => {
                if paused {
                    let editing = self.editing.clone();
                    self.flush(false, wall_ms(Instant::now()));
                    self.touched_in_pause(editing);
                    let focused = self.backend.focused();
                    self.touched_in_pause(focused);
                } else {
                    for handle in std::mem::take(&mut self.paused_fields) {
                        if let Some(e) = self.backend.read(&handle).map(guarded)
                            && (e.sensitive || has_text(&e))
                        {
                            self.protect(&e, handle);
                        }
                    }
                }
                self.editing = None;
                self.paused = paused;
                self.had_pause |= paused;
                if !paused {
                    self.baseline(true);
                }
                if let Some(ack) = ack {
                    let _ = ack.send(());
                }
            }
            Raw::Down { x, y, .. } if self.paused => {
                if self.backend.owner_at(x, y) != Some(self.own) {
                    let found = self.backend.element_at(x, y);
                    self.touched_in_pause(found);
                    std::thread::sleep(FOCUS_SETTLE);
                    let focused = self.backend.focused();
                    self.touched_in_pause(focused);
                }
            }
            Raw::Key(_, _) if self.paused => {
                let before = self.backend.focused();
                self.touched_in_pause(before);
                std::thread::sleep(FOCUS_SETTLE);
                let after = self.backend.focused();
                self.touched_in_pause(after);
            }
            _ if self.paused => {}
            Raw::Down { x, y, at } => {
                let t = wall_ms(at);
                let owner = self.backend.owner_at(x, y);
                if owner == Some(self.own) {
                    self.flush(true, t);
                    return;
                }
                self.flush(false, t);
                let element = match self.backend.element_at(x, y) {
                    Some((element, handle)) => {
                        let element = guarded(element);
                        if element.role.is_text() {
                            if self.allowed(element.pid).is_some() {
                                if element.sensitive || (self.had_pause && has_text(&element)) {
                                    self.protect(&element, handle.clone());
                                }
                                self.editing = Some((element, handle));
                                self.scrubbed = false;
                            }
                            return;
                        }
                        element
                    }
                    None => match owner {
                        Some(pid) => Element {
                            pid,
                            ..Element::default()
                        },
                        None => return,
                    },
                };
                let Some(app) = self.allowed(element.pid) else {
                    return;
                };
                let masks = self.live_masks();
                let shot = if at.elapsed() < STALE {
                    self.backend
                        .capture(x, y, element.bounds)
                        .map(|s| s.masked(&masks))
                } else {
                    None
                };
                (self.sink)(Action {
                    at: t,
                    kind: Kind::Click,
                    element,
                    key: None,
                    app,
                    shot,
                });
            }
            Raw::Key(Key::Tab, at) => {
                self.flush(false, wall_ms(at));
                std::thread::sleep(FOCUS_SETTLE);
                self.baseline(false);
            }
            Raw::Key(Key::Enter, at) => {
                let t = wall_ms(at);
                let single_line = self
                    .editing
                    .as_ref()
                    .is_some_and(|(e, _)| e.role == Role::TextField);
                let field = self.flush(true, t);
                if let (true, Some(element)) = (single_line, field)
                    && let Some(app) = self.allowed(element.pid)
                {
                    let element = Element {
                        value: None,
                        ..element
                    };
                    let shot = self.shot_of(&element);
                    (self.sink)(Action {
                        at: t,
                        kind: Kind::Key,
                        element,
                        key: Some("Enter".into()),
                        app,
                        shot,
                    });
                }
            }
            Raw::Key(Key::Combo(combo), _) if self.ignore.contains(&combo) => {}
            Raw::Key(Key::Combo(combo), at) => {
                let t = wall_ms(at);
                self.flush(true, t);
                let Some((element, _)) = self.backend.focused() else {
                    return;
                };
                let element = Element {
                    value: None,
                    ..guarded(element)
                };
                let Some(app) = self.allowed(element.pid) else {
                    return;
                };
                let shot = self.shot_of(&element);
                (self.sink)(Action {
                    at: t,
                    kind: Kind::Key,
                    element,
                    key: Some(combo),
                    app,
                    shot,
                });
            }
        }
    }

    fn shot_of(&mut self, element: &Element) -> Option<Shot> {
        let b = element.bounds?;
        let masks = self.live_masks();
        self.backend
            .capture(b.x + b.w / 2.0, b.y + b.h / 2.0, Some(b))
            .map(|s| Shot { click: None, ..s }.masked(&masks))
    }

    fn flush(&mut self, keep: bool, at: u64) -> Option<Element> {
        let (before, handle) = self.editing.take()?;
        let now = guarded(self.backend.read(&handle)?);
        let typed =
            now.value.as_deref().is_some_and(|v| !v.trim().is_empty()) && now.value != before.value;
        let prefilled = before
            .value
            .as_deref()
            .is_some_and(|v| !v.trim().is_empty());
        if typed && let Some(app) = self.allowed(now.pid) {
            let mut element = now.clone();
            if self.scrubbed || (self.had_pause && prefilled) {
                element.sensitive = true;
            }
            if element.sensitive {
                self.protect(&element, handle.clone());
            }
            let shot = self.shot_of(&element);
            if element.sensitive || element.role == Role::TextArea {
                element.value = None;
            }
            (self.sink)(Action {
                at,
                kind: Kind::Input,
                element,
                key: None,
                app,
                shot,
            });
        }
        if keep {
            self.editing = Some((now.clone(), handle));
        }
        Some(now)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    struct Fake {
        at: Vec<Element>,
        field: RefCell<Element>,
        owner: Option<u32>,
        slow: bool,
        gone: std::cell::Cell<bool>,
    }

    impl Backend for Fake {
        type Handle = ();
        fn element_at(&self, x: f64, _: f64) -> Option<(Element, ())> {
            let e = self.at.get(x as usize)?.clone();
            Some(if e.role.is_text() {
                (self.field.borrow().clone(), ())
            } else {
                (e, ())
            })
        }
        fn focused(&self) -> Option<(Element, ())> {
            Some((self.field.borrow().clone(), ()))
        }
        fn read(&self, _: &()) -> Option<Element> {
            (!self.gone.get()).then(|| self.field.borrow().clone())
        }
        fn app_name(&self, pid: u32) -> String {
            if pid == 2 {
                "Google Chrome".into()
            } else {
                "Ledger".into()
            }
        }
        fn capture(&self, _: f64, _: f64, _: Option<Bounds>) -> Option<Shot> {
            if self.slow {
                std::thread::sleep(Duration::from_millis(40));
            }
            Some(Shot {
                monitor: Bounds {
                    x: 0.0,
                    y: 0.0,
                    w: 100.0,
                    h: 100.0,
                },
                ..Shot::default()
            })
        }
        fn owner_at(&self, _: f64, _: f64) -> Option<u32> {
            self.owner
        }
    }

    fn run(fake: &Fake, skip: Skip, raws: Vec<Raw>, between: impl Fn(usize)) -> Vec<Action> {
        let out = RefCell::new(Vec::new());
        let mut p = Pipeline::new(fake, skip, |a| out.borrow_mut().push(a))
            .ignoring(vec!["Ctrl+Alt+R".into()]);
        for (i, raw) in raws.into_iter().enumerate() {
            p.handle(raw);
            between(i);
        }
        p.flush(false, wall_ms(Instant::now()));
        drop(p);
        out.into_inner()
    }

    fn down(x: f64) -> Raw {
        Raw::Down {
            x,
            y: 0.0,
            at: Instant::now(),
        }
    }

    fn el(role: Role, name: &str, pid: u32) -> Element {
        Element {
            role,
            name: name.into(),
            pid,
            ..Element::default()
        }
    }

    #[test]
    fn clicks_typing_and_enter_become_actions() {
        let fake = Fake {
            at: vec![
                el(Role::TextField, "", 1),
                el(Role::Button, "Save", 1),
                el(Role::Button, "Inbox", std::process::id()),
            ],
            field: RefCell::new(Element {
                value: Some(String::new()),
                ..el(Role::TextField, "Amount", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![
            down(0.0),
            Raw::Key(Key::Enter, Instant::now()),
            down(2.0),
            down(1.0),
        ];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| {
            if i == 0 {
                fake.field.borrow_mut().value = Some("120".into());
            }
        });
        let got: Vec<_> = acts
            .iter()
            .map(|a| {
                (
                    a.kind,
                    a.element.name.as_str(),
                    a.element.value.as_deref(),
                    a.key.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (Kind::Input, "Amount", Some("120"), None),
                (Kind::Key, "Amount", None, Some("Enter")),
                (Kind::Click, "Save", None, None)
            ]
        );
        assert!(acts.iter().all(|a| a.app == "Ledger"));
    }

    #[test]
    fn sensitive_values_and_skipped_apps_stay_out() {
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::Link, "Docs", 2)],
            field: RefCell::new(Element {
                value: Some(String::new()),
                sensitive: true,
                ..el(Role::TextField, "Password", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![down(0.0), down(1.0)];
        let acts = run(&fake, Box::new(|_, app| is_browser(app)), raws, |i| {
            if i == 0 {
                fake.field.borrow_mut().value = Some("hunter2".into());
            }
        });
        assert_eq!(acts.len(), 1);
        assert_eq!(
            (
                acts[0].kind,
                acts[0].element.value.as_deref(),
                acts[0].element.sensitive
            ),
            (Kind::Input, None, true)
        );
    }

    #[test]
    fn own_shortcuts_card_fields_and_text_areas_stay_private() {
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::TextArea, "", 1)],
            field: RefCell::new(Element {
                value: Some(String::new()),
                ..el(Role::TextField, "Card number", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![
            down(0.0),
            Raw::Key(Key::Combo("Ctrl+Alt+R".into()), Instant::now()),
            Raw::Key(Key::Combo("Ctrl+S".into()), Instant::now()),
        ];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| {
            if i == 0 {
                fake.field.borrow_mut().value = Some("4111 1111 1111 1111".into());
            }
        });
        let got: Vec<_> = acts
            .iter()
            .map(|a| {
                (
                    a.kind,
                    a.element.sensitive,
                    a.element.value.clone(),
                    a.key.clone(),
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (Kind::Input, true, None, None),
                (Kind::Key, true, None, Some("Ctrl+S".into()))
            ]
        );

        let notes = Fake {
            at: vec![el(Role::TextArea, "", 1)],
            field: RefCell::new(Element {
                value: Some("old".into()),
                ..el(Role::TextArea, "Notes", 1)
            }),
            ..Fake::default()
        };
        let acts = run(
            &notes,
            Box::new(|_, _| false),
            vec![down(0.0), down(5.0)],
            |i| {
                if i == 0 {
                    notes.field.borrow_mut().value = Some("old\nnew line".into());
                }
            },
        );
        assert_eq!(
            acts.iter()
                .map(|a| (a.kind, a.element.value.clone()))
                .collect::<Vec<_>>(),
            vec![(Kind::Input, None)]
        );
        assert!(
            looks_sensitive("One-time code")
                && looks_sensitive("PIN")
                && !looks_sensitive("Spinner")
                && !looks_sensitive("Amount")
        );
        assert!(
            is_browser("Google Chrome") && is_browser("msedge") && !is_browser("Archive Utility")
        );
    }

    #[test]
    fn unnamed_clicks_still_count_but_own_windows_never_do() {
        let fake = Fake {
            owner: Some(7),
            ..Fake::default()
        };
        let acts = run(&fake, Box::new(|_, _| false), vec![down(3.0)], |_| {});
        assert_eq!(
            acts.iter()
                .map(|a| (a.kind, a.element.pid))
                .collect::<Vec<_>>(),
            vec![(Kind::Click, 7)]
        );
        let own = Fake {
            owner: Some(std::process::id()),
            at: vec![el(Role::Button, "Stop", 1)],
            ..Fake::default()
        };
        assert!(run(&own, Box::new(|_, _| false), vec![down(0.0)], |_| {}).is_empty());
    }

    #[test]
    fn typing_while_paused_never_lands() {
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::Button, "Save", 1)],
            field: RefCell::new(Element {
                value: Some(String::new()),
                ..el(Role::TextField, "Note", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![
            down(0.0),
            Raw::Pause(true, None),
            Raw::Pause(false, None),
            down(1.0),
        ];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| {
            if i == 1 {
                fake.field.borrow_mut().value = Some("private".into());
            }
        });
        let got: Vec<_> = acts
            .iter()
            .map(|a| (a.kind, a.element.name.as_str()))
            .collect();
        assert_eq!(got, vec![(Kind::Click, "Save")]);
    }

    #[test]
    fn text_from_before_resume_never_lands() {
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::Button, "Save", 1)],
            field: RefCell::new(Element {
                value: Some(String::new()),
                ..el(Role::TextField, "Note", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![Raw::Pause(true, None), Raw::Pause(false, None), down(1.0)];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| match i {
            0 => fake.field.borrow_mut().value = Some("private".into()),
            1 => fake.field.borrow_mut().value = Some("private and more".into()),
            _ => {}
        });
        let got: Vec<_> = acts
            .iter()
            .map(|a| (a.kind, a.element.value.clone()))
            .collect();
        assert_eq!(got, vec![(Kind::Input, None), (Kind::Click, None)]);
        assert!(acts.iter().all(|a| a.at > 0));
    }

    #[test]
    fn steps_are_stamped_in_the_order_they_happened() {
        let bounds = Some(Bounds {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        });
        let fake = Fake {
            at: vec![
                el(Role::TextField, "", 1),
                Element {
                    bounds,
                    ..el(Role::Button, "Save", 1)
                },
            ],
            field: RefCell::new(Element {
                value: Some(String::new()),
                bounds,
                ..el(Role::TextField, "Name", 1)
            }),
            slow: true,
            ..Fake::default()
        };
        let raws = vec![
            down(0.0),
            down(1.0),
            Raw::Key(Key::Combo("Ctrl+S".into()), Instant::now()),
        ];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| {
            if i == 0 {
                fake.field.borrow_mut().value = Some("Ada".into());
            }
        });
        assert_eq!(
            acts.iter().map(|a| a.kind).collect::<Vec<_>>(),
            vec![Kind::Input, Kind::Click, Kind::Key]
        );
        assert!(
            acts.windows(2).all(|w| w[0].at <= w[1].at),
            "{:?}",
            acts.iter().map(|a| a.at).collect::<Vec<_>>()
        );
    }

    #[test]
    fn prefilled_fields_after_a_pause_stay_private() {
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::Button, "Save", 1)],
            field: RefCell::new(Element {
                value: Some(String::new()),
                ..el(Role::TextField, "Note", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![
            Raw::Pause(true, None),
            Raw::Pause(false, None),
            down(1.0),
            down(0.0),
            down(1.0),
        ];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| match i {
            0 => fake.field.borrow_mut().value = Some("typed while paused".into()),
            3 => fake.field.borrow_mut().value = Some("typed while paused, then more".into()),
            _ => {}
        });
        let inputs: Vec<_> = acts
            .iter()
            .filter(|a| a.kind == Kind::Input)
            .map(|a| (a.element.sensitive, a.element.value.clone()))
            .collect();
        assert_eq!(inputs, vec![(true, None)]);
    }

    #[test]
    fn private_fields_stay_covered_in_later_screenshots() {
        let bounds = Some(Bounds {
            x: 10.0,
            y: 10.0,
            w: 20.0,
            h: 10.0,
        });
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::Button, "Save", 1)],
            field: RefCell::new(Element {
                value: Some(String::new()),
                bounds,
                ..el(Role::TextField, "Card number", 1)
            }),
            ..Fake::default()
        };
        let acts = run(
            &fake,
            Box::new(|_, _| false),
            vec![down(0.0), down(1.0), down(1.0)],
            |i| {
                if i == 0 {
                    fake.field.borrow_mut().value = Some("4111".into());
                }
            },
        );
        assert_eq!(acts.len(), 3);
        assert!(
            acts.iter().all(|a| a
                .shot
                .as_ref()
                .is_some_and(|s| s.masks == vec![[0.1, 0.1, 0.2, 0.1]])),
            "{:?}",
            acts.iter()
                .map(|a| a.shot.as_ref().map(|s| s.masks.clone()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn masks_follow_private_fields_and_drop_when_they_go() {
        let at = |x: f64| {
            Some(Bounds {
                x,
                y: 10.0,
                w: 20.0,
                h: 10.0,
            })
        };
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::Button, "Save", 1)],
            field: RefCell::new(Element {
                value: Some("typed while paused".into()),
                bounds: at(10.0),
                ..el(Role::TextField, "Note", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![
            Raw::Pause(true, None),
            Raw::Pause(false, None),
            down(1.0),
            down(1.0),
            down(1.0),
        ];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| match i {
            2 => fake.field.borrow_mut().bounds = at(50.0),
            3 => fake.gone.set(true),
            _ => {}
        });
        let masks: Vec<_> = acts
            .iter()
            .map(|a| a.shot.as_ref().map(|s| s.masks.clone()).unwrap_or_default())
            .collect();
        assert_eq!(
            masks,
            vec![
                vec![[0.1, 0.1, 0.2, 0.1]],
                vec![[0.5, 0.1, 0.2, 0.1]],
                vec![]
            ]
        );
    }

    struct Form {
        fields: RefCell<Vec<Element>>,
        focus: std::cell::Cell<Option<usize>>,
    }

    impl Backend for Form {
        type Handle = usize;
        fn element_at(&self, x: f64, _: f64) -> Option<(Element, usize)> {
            let i = x as usize;
            match self.fields.borrow().get(i) {
                Some(e) => Some((e.clone(), i)),
                None => Some((
                    Element {
                        bounds: Some(Bounds {
                            x: 0.0,
                            y: 90.0,
                            w: 10.0,
                            h: 5.0,
                        }),
                        ..el(Role::Button, "Pay", 1)
                    },
                    99,
                )),
            }
        }
        fn focused(&self) -> Option<(Element, usize)> {
            let i = self.focus.get()?;
            self.fields.borrow().get(i).cloned().map(|e| (e, i))
        }
        fn read(&self, h: &usize) -> Option<Element> {
            self.fields.borrow().get(*h).cloned()
        }
        fn app_name(&self, _: u32) -> String {
            "Shop".into()
        }
        fn capture(&self, _: f64, _: f64, _: Option<Bounds>) -> Option<Shot> {
            Some(Shot {
                monitor: Bounds {
                    x: 0.0,
                    y: 0.0,
                    w: 100.0,
                    h: 100.0,
                },
                ..Shot::default()
            })
        }
        fn owner_at(&self, x: f64, _: f64) -> Option<u32> {
            (x >= 50.0).then(std::process::id)
        }
    }

    #[test]
    fn every_field_filled_while_paused_is_covered_after_resume() {
        let field = |name: &str, y: f64| Element {
            value: Some(String::new()),
            bounds: Some(Bounds {
                x: 10.0,
                y,
                w: 20.0,
                h: 10.0,
            }),
            ..el(Role::TextField, name, 1)
        };
        let form = Form {
            fields: RefCell::new(vec![field("Card", 10.0), field("Code", 30.0)]),
            focus: std::cell::Cell::new(Some(0)),
        };
        let out = RefCell::new(Vec::new());
        let mut p = Pipeline::new(&form, Box::new(|_, _| false), |a| out.borrow_mut().push(a));
        p.handle(Raw::Pause(true, None));
        form.fields.borrow_mut()[0].value = Some("4111".into());
        form.focus.set(Some(1));
        p.handle(Raw::Down {
            x: 1.0,
            y: 0.0,
            at: Instant::now(),
        });
        form.fields.borrow_mut()[1].value = Some("123".into());
        form.focus.set(None);
        p.handle(Raw::Pause(false, None));
        p.handle(Raw::Down {
            x: 5.0,
            y: 0.0,
            at: Instant::now(),
        });
        drop(p);
        let acts = out.into_inner();
        assert_eq!(acts.len(), 1);
        assert_eq!(
            acts[0].shot.as_ref().unwrap().masks,
            vec![[0.1, 0.1, 0.2, 0.1], [0.1, 0.3, 0.2, 0.1]]
        );
    }

    #[test]
    fn hidden_private_fields_come_back_covered() {
        let at = Some(Bounds {
            x: 10.0,
            y: 10.0,
            w: 20.0,
            h: 10.0,
        });
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::Button, "Save", 1)],
            field: RefCell::new(Element {
                value: Some("typed while paused".into()),
                bounds: at,
                ..el(Role::TextField, "Note", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![
            Raw::Pause(true, None),
            Raw::Pause(false, None),
            down(1.0),
            down(1.0),
            down(1.0),
        ];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| match i {
            2 => fake.field.borrow_mut().bounds = None,
            3 => fake.field.borrow_mut().bounds = at,
            _ => {}
        });
        let counts: Vec<_> = acts
            .iter()
            .map(|a| a.shot.as_ref().map_or(0, |s| s.masks.len()))
            .collect();
        assert_eq!(counts, vec![1, 0, 1]);
    }

    #[test]
    fn pausing_from_openscribe_keeps_track_of_the_field() {
        let field = |name: &str| Element {
            value: Some(String::new()),
            bounds: Some(Bounds {
                x: 10.0,
                y: 10.0,
                w: 20.0,
                h: 10.0,
            }),
            ..el(Role::TextField, name, 1)
        };
        let form = Form {
            fields: RefCell::new(vec![field("Note")]),
            focus: std::cell::Cell::new(Some(0)),
        };
        let out = RefCell::new(Vec::new());
        let mut p = Pipeline::new(&form, Box::new(|_, _| false), |a| out.borrow_mut().push(a));
        p.handle(Raw::Down {
            x: 0.0,
            y: 0.0,
            at: Instant::now(),
        });
        p.handle(Raw::Down {
            x: 50.0,
            y: 0.0,
            at: Instant::now(),
        });
        form.focus.set(None);
        p.handle(Raw::Pause(true, None));
        form.fields.borrow_mut()[0].value = Some("private".into());
        p.handle(Raw::Pause(false, None));
        p.handle(Raw::Down {
            x: 5.0,
            y: 0.0,
            at: Instant::now(),
        });
        drop(p);
        let acts = out.into_inner();
        assert_eq!(
            acts.last().unwrap().shot.as_ref().unwrap().masks,
            vec![[0.1, 0.1, 0.2, 0.1]]
        );
    }

    #[test]
    fn fields_hidden_at_resume_are_covered_when_they_return() {
        let at = Some(Bounds {
            x: 10.0,
            y: 10.0,
            w: 20.0,
            h: 10.0,
        });
        let fake = Fake {
            at: vec![el(Role::TextField, "", 1), el(Role::Button, "Save", 1)],
            field: RefCell::new(Element {
                value: Some(String::new()),
                bounds: at,
                ..el(Role::TextField, "Note", 1)
            }),
            ..Fake::default()
        };
        let raws = vec![
            Raw::Pause(true, None),
            Raw::Pause(false, None),
            down(1.0),
            down(1.0),
        ];
        let acts = run(&fake, Box::new(|_, _| false), raws, |i| match i {
            0 => {
                let mut f = fake.field.borrow_mut();
                f.value = Some("private".into());
                f.bounds = None;
            }
            2 => fake.field.borrow_mut().bounds = at,
            _ => {}
        });
        let counts: Vec<_> = acts
            .iter()
            .map(|a| a.shot.as_ref().map_or(0, |s| s.masks.len()))
            .collect();
        assert_eq!(counts, vec![0, 1]);
    }

    #[test]
    fn fields_opened_and_left_by_keyboard_during_a_pause_are_covered() {
        let field = |name: &str| Element {
            value: Some(String::new()),
            bounds: Some(Bounds {
                x: 10.0,
                y: 10.0,
                w: 20.0,
                h: 10.0,
            }),
            ..el(Role::TextField, name, 1)
        };
        let form = Form {
            fields: RefCell::new(vec![field("Find")]),
            focus: std::cell::Cell::new(None),
        };
        let out = RefCell::new(Vec::new());
        let mut p = Pipeline::new(&form, Box::new(|_, _| false), |a| out.borrow_mut().push(a));
        p.handle(Raw::Pause(true, None));
        form.focus.set(Some(0));
        form.fields.borrow_mut()[0].value = Some("private".into());
        p.handle(Raw::Key(Key::Tab, Instant::now()));
        form.focus.set(None);
        p.handle(Raw::Pause(false, None));
        p.handle(Raw::Down {
            x: 5.0,
            y: 0.0,
            at: Instant::now(),
        });
        drop(p);
        assert_eq!(
            out.into_inner()[0].shot.as_ref().unwrap().masks,
            vec![[0.1, 0.1, 0.2, 0.1]]
        );
    }

    #[test]
    fn late_clicks_keep_their_step_but_not_a_stale_screenshot() {
        let fake = Fake {
            at: vec![el(Role::Button, "Save", 1)],
            ..Fake::default()
        };
        let late = Raw::Down {
            x: 0.0,
            y: 0.0,
            at: Instant::now() - STALE * 2,
        };
        let acts = run(&fake, Box::new(|_, _| false), vec![late, down(0.0)], |_| {});
        assert_eq!(
            acts.iter().map(|a| a.shot.is_some()).collect::<Vec<_>>(),
            vec![false, true]
        );
    }
}
