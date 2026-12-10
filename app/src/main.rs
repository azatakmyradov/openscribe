#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod brand;
mod desktop;
mod keys;
mod menus;
mod scenes;
mod shell;
mod state;
mod theme;
mod ui;
mod worker;

pub const REPORT_SHORTCUT: &str = if cfg!(target_os = "macos") {
    "⇧⌘F"
} else {
    "Ctrl+Shift+F"
};

pub const TITLEBAR_H: f32 = 48.0;

#[cfg(test)]
mod tests;

use openscribe_core::model::{FeedbackKind, now};
use rune::{AppSpec, Chrome, CloseResponse, ImageCache, Key, KeyEvent, Tx, Waker};

use state::{App, Modal, Screen};

fn setup(s: &mut App, waker: Waker) {
    s.cache = Some(ImageCache::new(waker.clone()));
    if rune::is_headless() {
        return;
    }
    let inbox = worker::Inbox::new(waker);
    let (worker, thread) = worker::start(worker::data_dir(), inbox.clone());
    s.worker = Some(worker);
    s.worker_thread = thread;
    s.inbox = Some(inbox);
}

fn poll(s: &mut App, t: f64, tx: &mut Tx) -> bool {
    s.clock = t;
    let mut changed = s.poll_inbox();
    let ready = s.images.borrow().values().filter(|i| i.is_ready()).count();
    if ready != s.images_ready {
        s.images_ready = ready;
        changed = true;
    }
    let wall = now();
    if wall / 60 != s.wall / 60 {
        changed = true;
    }
    s.wall = wall;
    if openscribe_native::SUPPORTED
        && s.permissions_needed
        && (matches!(s.modal, Some(state::Modal::Permissions))
            || s.screen == state::Screen::Settings)
    {
        let now = state::Permissions::check();
        changed |= now != s.permissions;
        s.permissions = now;
        tx.wake_at(t + 1.0);
    }
    if let Some(n) = &s.notice {
        if n.until <= t {
            s.notice = None;
            changed = true;
        } else {
            tx.wake_at(n.until);
        }
    }
    if let Some(session) = &s.session {
        let elapsed = session.elapsed();
        if session.paused_since.is_none() {
            tx.wake_at(t + 1.0 - f64::from(elapsed.subsec_millis()) / 1000.0 + 0.01);
        }
        if elapsed.as_secs() != s.hud_second {
            s.hud_second = elapsed.as_secs();
            changed = true;
        }
    }
    shell::sync(s);
    changed
}

fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let cmd = ev.mods.cmd && !ev.mods.alt;
    let busy = !matches!(s.modal, None | Some(Modal::Shortcuts));
    if cmd && ev.mods.shift && ev.is_command('f') {
        if !busy {
            s.open_report(FeedbackKind::Bug);
        }
        return true;
    }
    if ev.key == Key::Escape {
        if s.menu.take().is_some() {
            return true;
        }
        if s.redacting_step.take().is_some() {
            return true;
        }
        if matches!(s.modal, Some(Modal::Shortcuts)) {
            s.modal = None;
            return true;
        }
    }
    let back = if cfg!(target_os = "macos") {
        ev.mods.cmd && ev.is_command('[')
    } else {
        ev.mods.alt && ev.key == Key::Left
    };
    if back {
        if s.modal.is_none() {
            s.back();
        }
        return true;
    }
    if !cmd || ev.mods.shift {
        return false;
    }
    if ev.is_command('/') {
        if !busy {
            s.modal = if s.modal.is_some() {
                None
            } else {
                Some(Modal::Shortcuts)
            };
        }
        return true;
    }
    if s.modal.is_some() {
        return ['1', '2', '3', ',', 'n', 'r', 'f']
            .into_iter()
            .any(|c| ev.is_command(c));
    }
    let to = |c: char| match c {
        '1' => Some(Screen::Guides),
        '2' => Some(Screen::Sops),
        '3' => Some(Screen::Feedback),
        ',' => Some(Screen::Settings),
        _ => None,
    };
    if let Some(screen) = ['1', '2', '3', ',']
        .into_iter()
        .find(|c| ev.is_command(*c))
        .and_then(to)
    {
        s.go(screen);
        return true;
    }
    if ev.is_command('n') {
        s.new_guide();
        return true;
    }
    if ev.is_command('r') {
        s.toggle_recording(tx);
        return true;
    }
    if ev.is_command('f') {
        s.go(Screen::Guides);
        s.search.focused = true;
        return true;
    }
    false
}

fn close_request(s: &mut App, tx: &mut Tx) -> CloseResponse {
    if s.close_to_tray && shell::has_tray() {
        shell::leave_dock();
    } else {
        tx.quit();
    }
    CloseResponse::Close
}

fn main() {
    if !rune::is_headless() && !rune::single_instance("dev.openscribe.app") {
        return;
    }
    let spec = AppSpec {
        min_size: Some((1000.0, 520.0)),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        scenes: scenes::SCENES,
        ..AppSpec::new("OpenScribe", (1180.0, 780.0), state::init, ui::view)
    };
    let mut app = rune::App::new(spec);
    app = if cfg!(windows) {
        app.titlebar(rune::Titlebar::new(TITLEBAR_H))
    } else {
        app.chrome(Chrome {
            full_size_content: true,
            traffic_lights: Some((16.0, 25.0)),
            drag_regions: true,
        })
    };
    if cfg!(target_os = "macos") {
        app = menus::install(app);
    }
    if !rune::is_headless() {
        let _ = rune::set_app_icon(brand::png(brand::Mark::Idle, 256));
    }
    shell::init(app.handle());
    app.keep_running()
        .on_ready(|_| shell::start_tray())
        .turn_scope(|_| {}, |s: &mut App| shell::sync(s))
        .on_close_request(close_request)
        .on_reopen(|_: &mut App, visible: bool, _: &mut Tx| !visible && shell::show_main())
        .global_shortcut_named(
            keys::RECORD,
            "record",
            "Start or stop recording",
            |s: &mut App, tx: &mut Tx| s.toggle_recording(tx),
        )
        .global_shortcut_named(
            keys::PAUSE,
            "pause",
            "Pause or resume recording",
            |s: &mut App, _: &mut Tx| s.toggle_pause(),
        )
        .global_shortcut_named(
            keys::SHOW,
            "show",
            "Show OpenScribe",
            |_: &mut App, _: &mut Tx| {
                shell::show_main();
            },
        )
        .on_quit(|s: &mut App, _: &mut Tx| s.shut_down())
        .run();
}
