use std::sync::{Mutex, OnceLock, PoisonError};

use rune::{
    Align, AppHandle, DisplayTarget, OverlayPlacement, ScreenEdge, SharedWindowSpec, Tray,
    TrayEvent, TrayIcon, TrayItem, TraySpec, Tx, WindowHandle, WindowOptions,
};

use crate::brand::{self, Mark};
use crate::keys;
use crate::state::{self, App, Screen};
use crate::ui;

static MAIN: OnceLock<AppHandle<App>> = OnceLock::new();
static TRAY: Mutex<Option<Shown>> = Mutex::new(None);
static HUD: Mutex<Option<Hud>> = Mutex::new(None);

struct Hud {
    window: WindowHandle,
    laid_out_open: bool,
}
static ISLAND: Mutex<Island> = Mutex::new(Island {
    notch: None,
    bar: 24.0,
});

const MAC: bool = cfg!(target_os = "macos");

pub const HUD_SIZE: (f32, f32) = (520.0, 76.0);

struct Shown {
    tray: Tray,
    view: TrayView,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct TrayView {
    recording: Option<bool>,
    steps: usize,
    recent: Vec<(String, String)>,
    clock: Option<String>,
}

impl TrayView {
    fn of(s: &App) -> TrayView {
        let recording = s.recording().map(|(_, paused)| paused);
        let steps = s
            .recording()
            .and_then(|(g, _)| s.lib.guide(g))
            .map_or(0, |g| g.action_count());
        let recent = s
            .lib
            .guides
            .iter()
            .filter(|g| !g.recording)
            .take(5)
            .map(|g| (g.id.clone(), g.title.clone()))
            .collect();
        let clock = if MAC { clock(s) } else { None };
        TrayView {
            recording,
            steps,
            recent,
            clock,
        }
    }

    fn mark(&self) -> Mark {
        match self.recording {
            None => Mark::Idle,
            Some(false) => Mark::Recording,
            Some(true) => Mark::Paused,
        }
    }

    fn icon(&self) -> TrayIcon {
        let mark = self.mark();
        if MAC {
            // 18 points tall in the menu bar, at 1x and 2x. Black glyphs are templates.
            return TrayIcon::rgba(18, 18, brand::menu_bar_rgba(mark, 18))
                .with_rgba(36, 36, brand::menu_bar_rgba(mark, 36))
                .template(mark != Mark::Recording);
        }
        TrayIcon::rgba(32, 32, brand::rgba(mark, 32))
            .with_rgba(16, 16, brand::rgba(mark, 16))
            .with_rgba(24, 24, brand::rgba(mark, 24))
            .with_rgba(48, 48, brand::rgba(mark, 48))
    }

    fn tooltip(&self) -> String {
        let steps = crate::ui::common::plural(self.steps, "step", "steps");
        match self.recording {
            None => format!("OpenScribe — {} to record", keys::global(keys::RECORD)),
            Some(false) => format!("OpenScribe — Recording · {steps}"),
            Some(true) => format!("OpenScribe — Paused · {steps}"),
        }
    }

    fn menu(&self) -> Vec<TrayItem> {
        let hint = |item: TrayItem, chord: &str| match chord.parse() {
            Ok(shortcut) => item.key_equivalent(shortcut),
            Err(_) => item,
        };
        let mut items = Vec::new();
        match self.recording {
            None => items.push(hint(
                TrayItem::action("record", "Start recording"),
                keys::RECORD,
            )),
            Some(paused) => {
                items.push(hint(
                    TrayItem::action("record", "Stop and open guide"),
                    keys::RECORD,
                ));
                items.push(hint(
                    TrayItem::action(
                        "pause",
                        if paused {
                            "Resume recording"
                        } else {
                            "Pause recording"
                        },
                    ),
                    keys::PAUSE,
                ));
            }
        }
        items.push(TrayItem::action("new", "New guide"));
        if !self.recent.is_empty() {
            let recent = self
                .recent
                .iter()
                .map(|(id, title)| TrayItem::action(format!("guide:{id}"), short(title)))
                .collect::<Vec<_>>();
            items.push(TrayItem::submenu("Recent guides", recent));
        }
        items.push(TrayItem::Separator);
        items.push(hint(
            TrayItem::action("open", "Open OpenScribe"),
            keys::SHOW,
        ));
        items.push(TrayItem::action("shortcuts", "Keyboard shortcuts"));
        items.push(TrayItem::action("settings", "Settings"));
        items.push(TrayItem::Separator);
        items.push(TrayItem::action("quit", "Quit OpenScribe"));
        items
    }
}

fn short(title: &str) -> String {
    let mut out: String = title.chars().take(48).collect();
    if title.chars().count() > 48 {
        out.push('…');
    }
    out
}

pub fn init(handle: AppHandle<App>) {
    let _ = MAIN.set(handle);
}

pub fn start_tray() {
    let Some(handle) = MAIN.get().cloned() else {
        return;
    };
    let mut slot = TRAY.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.is_some() {
        return;
    }
    let view = TrayView::default();
    let spec = TraySpec::new("openscribe", "OpenScribe", view.icon())
        .tooltip(view.tooltip())
        .menu(view.menu())
        .menu_on_primary_click(MAC);
    let events = handle.clone();
    let made = Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => {
            show_main();
        }
        TrayEvent::Menu(id) => events.update(move |s, tx| menu(s, &id, tx)),
        _ => {}
    });
    match made {
        Ok(tray) => {
            *slot = Some(Shown { tray, view });
            drop(slot);
            handle.update(|_, _| {});
        }
        Err(e) => eprintln!("openscribe: no tray icon: {e}"),
    }
}

pub fn leave_dock() {
    if let Some(h) = MAIN.get().filter(|_| MAC && !rune::is_headless()) {
        h.set_dock_icon(false);
    }
}

pub fn has_tray() -> bool {
    TRAY.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|t| t.tray.host_shown() != Some(false))
}

fn menu(s: &mut App, id: &str, tx: &mut Tx) {
    match id {
        "record" => s.toggle_recording(tx),
        "pause" => s.toggle_pause(),
        "quit" => {
            if let Some(h) = MAIN.get() {
                h.quit();
            }
        }
        other => {
            show_main();
            s.modal = None;
            match other {
                "new" => s.new_guide(),
                "settings" => s.go(Screen::Settings),
                "shortcuts" => s.modal = Some(state::Modal::Shortcuts),
                id => {
                    if let Some(guide) = id
                        .strip_prefix("guide:")
                        .filter(|g| s.lib.guide(g).is_some())
                    {
                        s.go(Screen::Guide(guide.to_string()));
                    }
                }
            }
        }
    }
}

pub fn show_main() -> bool {
    let Some(h) = MAIN.get().filter(|_| !rune::is_headless()) else {
        return false;
    };
    h.set_dock_icon(true);
    h.open();
    h.show();
    h.focus();
    true
}

pub fn tuck_main() -> bool {
    let Some(h) = MAIN.get().filter(|_| !rune::is_headless()) else {
        return false;
    };
    h.minimize();
    true
}

pub fn sync(s: &App) {
    if rune::is_headless() {
        return;
    }
    if let Some(shown) = TRAY.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        let view = TrayView::of(s);
        if view != shown.view {
            if view.mark() != shown.view.mark() {
                let _ = shown.tray.set_icon(view.icon());
            }
            shown.tray.set_tooltip(view.tooltip());
            if view.clock != shown.view.clock {
                shown.tray.set_title(view.clock.clone().unwrap_or_default());
            }
            if view.recording != shown.view.recording || view.recent != shown.view.recent {
                shown.tray.set_menu(view.menu());
            }
            shown.view = view;
        }
    }
    let want = s.show_hud && s.recording().is_some();
    let mut hud = HUD.lock().unwrap_or_else(PoisonError::into_inner);
    if hud.as_ref().is_some_and(|h| h.window.is_closed()) {
        *hud = None;
    }
    match (want, hud.as_mut()) {
        (true, None) => {
            if let Some(h) = MAIN.get() {
                let (target, placement) = if MAC {
                    island_place(s.island_open)
                } else {
                    hud_place()
                };
                let window = h.open_shared_window(hud_spec());
                window.place(target, placement);
                *hud = Some(Hud {
                    window,
                    laid_out_open: s.island_open,
                });
            }
        }
        (true, Some(shown)) if MAC && shown.laid_out_open != s.island_open => {
            let (target, placement) = island_place(s.island_open);
            shown.window.place(target, placement);
            shown.laid_out_open = s.island_open;
        }
        (false, Some(_)) => {
            if let Some(shown) = hud.take() {
                shown.window.close();
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Island {
    pub notch: Option<f32>,
    pub bar: f32,
}

impl Island {
    pub const FAKE_NOTCH: f32 = 184.0;
    pub const WING: f32 = 72.0;
    pub const DROP: f32 = 58.0;

    pub fn size(self, open: bool) -> (f32, f32) {
        let closed = self.notch.map_or(128.0, |n| n + 2.0 * Island::WING);
        if open {
            (closed.max(380.0), self.bar + Island::DROP)
        } else {
            (closed, self.bar)
        }
    }
}

pub fn island() -> Island {
    *ISLAND.lock().unwrap_or_else(PoisonError::into_inner)
}

fn island_place(open: bool) -> (DisplayTarget, OverlayPlacement) {
    let displays = rune::displays();
    let display = displays.iter().find(|d| d.primary).or(displays.first());
    let mut island = Island {
        notch: None,
        bar: 24.0,
    };
    let mut centre = None;
    let mut target = DisplayTarget::Primary;
    if let Some(d) = display {
        let [x, y, w, _] = d.native_bounds();
        let scale = if d.scale > 0.0 { d.scale } else { 1.0 };
        let ((_, wy), _) = d.work_area();
        let bar = f64::from(wy - d.position.1) / scale;
        if (18.0..=44.0).contains(&bar) {
            island.bar = bar as f32;
        }
        centre = Some(w as f32 / 2.0);
        if let Some(n) = openscribe_native::notches()
            .into_iter()
            .find(|n| (n.screen.x - x).abs() < 1.0 && (n.screen.y - y).abs() < 1.0)
        {
            island = Island {
                notch: Some(n.width as f32),
                bar: n.height as f32,
            };
            centre = Some((n.left + n.width / 2.0) as f32);
        }
        if let Some(id) = d.id.clone() {
            target = DisplayTarget::Id(id);
        }
    }
    if std::env::var_os("OPENSCRIBE_FAKE_NOTCH").is_some_and(|v| v == "1") && island.notch.is_none()
    {
        island = Island {
            notch: Some(Island::FAKE_NOTCH),
            bar: island.bar.max(32.0),
        };
    }
    *ISLAND.lock().unwrap_or_else(PoisonError::into_inner) = island;
    let (width, height) = island.size(open);
    let x = centre.unwrap_or(width / 2.0) - width / 2.0;
    (
        target,
        OverlayPlacement::Rect {
            x: x.round(),
            y: 0.0,
            width,
            height,
        },
    )
}

const HUD_GAP: f32 = 14.0;

/// `WindowHandle::place` measures edges from the whole display, so the work area is applied
/// here as a rect.
fn hud_place() -> (DisplayTarget, OverlayPlacement) {
    let edge = OverlayPlacement::Edge {
        edge: ScreenEdge::Bottom,
        margin: HUD_GAP,
        align: Align::Center,
        inset: 0.0,
    };
    let displays = rune::displays();
    let Some(d) = displays.iter().find(|d| d.primary).or(displays.first()) else {
        return (DisplayTarget::Primary, edge);
    };
    let Some(id) = d.id.clone() else {
        return (DisplayTarget::Primary, edge);
    };
    let scale = if d.scale > 0.0 { d.scale as f32 } else { 1.0 };
    let ((wx, wy), (ww, wh)) = d.work_area();
    let left = (wx - d.position.0) as f32 / scale;
    let top = (wy - d.position.1) as f32 / scale;
    let (w, h) = (ww as f32 / scale, wh as f32 / scale);
    let x = left + (w - HUD_SIZE.0) / 2.0;
    let y = top + h - HUD_SIZE.1 - HUD_GAP + 10.0;
    (
        DisplayTarget::Id(id),
        OverlayPlacement::Rect {
            x: x.round(),
            y: y.round(),
            width: HUD_SIZE.0,
            height: HUD_SIZE.1,
        },
    )
}

/// `NSWindowCollectionBehavior`: can join all Spaces, stationary, ignores cycle, full-screen
/// auxiliary.
const SPACES: usize = 1 | 1 << 4 | 1 << 6 | 1 << 8;

fn hud_spec() -> SharedWindowSpec<App> {
    let hidden = std::env::var_os("OPENSCRIBE_HUD_IN_CAPTURE").is_none_or(|v| v != "1");
    let options = WindowOptions::default()
        .borderless(true)
        .transparent(true)
        .always_on_top(true)
        .resizable(false)
        .min_size((0.0, 0.0))
        .windows(|w| {
            w.no_activate(true)
                .tool_window(true)
                .skip_taskbar(true)
                .exclude_from_capture(hidden)
        })
        // Over the menu bar (24) and status items (25), under the menus they open (101), on
        // every Space and beside full-screen apps.
        .macos(|m| {
            m.nonactivating_panel(true)
                .exclude_from_capture(hidden)
                .shadow(false)
                .level(27)
                .collection_behavior(SPACES)
        });
    let size = if MAC { island().size(false) } else { HUD_SIZE };
    SharedWindowSpec::new("hud", "OpenScribe recording", size, ui::hud::view)
        .options(options)
        .open_inactive()
        .poll(hud_poll)
}

fn hud_poll(s: &mut App, t: f64, tx: &mut Tx) -> bool {
    let Some(session) = &s.session else {
        return false;
    };
    let elapsed = session.elapsed();
    let paused = session.paused_since.is_some();
    let secs = elapsed.as_secs();
    if !paused {
        tx.wake_at(t + 1.0 - f64::from(elapsed.subsec_millis()) / 1000.0 + 0.01);
    }
    if secs == s.hud_second {
        return false;
    }
    s.hud_second = secs;
    true
}

pub fn clock(s: &App) -> Option<String> {
    s.session.as_ref().map(|x| state::clock(x.elapsed()))
}
