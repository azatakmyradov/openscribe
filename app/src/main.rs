#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;
mod scenes;
mod state;
mod theme;
mod ui;
mod worker;

pub const REPORT_SHORTCUT: &str = if cfg!(target_os = "macos") { "⇧⌘F" } else { "Ctrl+Shift+F" };

#[cfg(test)]
mod tests;

use openscribe_core::model::{FeedbackKind, now};
use rune::{AppSpec, Chrome, ImageCache, Key, KeyEvent, Tx, Waker};

use state::App;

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
    if openscribe_native::SUPPORTED && s.permissions_needed && (matches!(s.modal, Some(state::Modal::Permissions)) || s.screen == state::Screen::Settings) {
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
    changed
}

fn on_key(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if ev.mods.cmd && ev.mods.shift && ev.is_command('f') {
        s.open_report(FeedbackKind::Bug);
        return true;
    }
    if ev.mods.cmd && !ev.mods.shift && ev.is_command('n') && s.modal.is_none() {
        s.new_guide();
        return true;
    }
    if ev.key == Key::Escape {
        if s.menu.take().is_some() {
            return true;
        }
        if s.redacting_step.take().is_some() {
            return true;
        }
    }
    let back = if cfg!(target_os = "macos") { ev.mods.cmd && ev.is_command('[') } else { ev.mods.alt && ev.key == Key::Left };
    if back {
        s.back();
        return true;
    }
    false
}

fn main() {
    let chrome = Chrome { full_size_content: true, traffic_lights: Some((16.0, 25.0)), drag_regions: true };
    let spec = AppSpec {
        min_size: Some((980.0, 640.0)),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        scenes: scenes::SCENES,
        ..AppSpec::new("OpenScribe", (1240.0, 820.0), state::init, ui::view)
    };
    rune::App::new(spec)
        .chrome(chrome)
        .global_shortcut_named("mod+alt+r", "record", "Start or stop recording", |s: &mut App, tx: &mut Tx| {
            if s.recording().is_some() { s.stop_recording(tx) } else { s.start_recording(tx) }
        })
        .global_shortcut_named("mod+alt+p", "pause", "Pause or resume recording", |s: &mut App, _: &mut Tx| s.toggle_pause())
        .on_quit(|s: &mut App, _: &mut Tx| s.shut_down())
        .run();
}
