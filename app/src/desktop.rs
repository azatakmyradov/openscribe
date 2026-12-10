use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use openscribe_core::capture::{Capture, Sessions, StepParts, make_step};
use openscribe_core::describe::{Event, EventKind, Target};
use openscribe_core::model::{Guide, Id, Rect, Step};
use openscribe_native::{Action, Kind, Recorder, Role};

use crate::worker::{Inbox, Msg};

pub const PLACEHOLDER_TITLE: &str = "Desktop recording";

pub fn shortcut(action: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌥⌘{action}")
    } else {
        format!("Ctrl+Alt+{action}")
    }
}

pub struct Session {
    pub guide: Id,
    recorder: Recorder,
}

impl Session {
    pub fn set_paused(&self, paused: bool) -> bool {
        self.recorder.set_paused(paused)
    }
}

pub fn start(media: &Path, sessions: &Arc<Sessions>, inbox: &Inbox) -> Result<Session, String> {
    let mut guide = Guide::new(PLACEHOLDER_TITLE);
    guide.recording = true;
    let id = guide.id.clone();
    let browser_busy = sessions.clone();
    let skip = Box::new(move |_: u32, app: &str| {
        openscribe_native::is_browser(app) && browser_busy.covering()
    });
    let (out, media, gid, titled) = (
        inbox.clone(),
        media.to_path_buf(),
        id.clone(),
        AtomicBool::new(false),
    );
    let published = Arc::new(Mutex::new(()));
    let publishing = published.lock().unwrap_or_else(PoisonError::into_inner);
    let wait = published.clone();
    let recorder = Recorder::start(
        skip,
        vec![shortcut("R"), shortcut("P"), shortcut("O")],
        move |a| {
            drop(wait.lock());
            deliver(&out, &media, &gid, &titled, a);
        },
    )?;
    inbox.push(Msg::Capture(Capture::Started(guide)));
    sessions.attach_to(Some(id.clone()));
    drop(publishing);
    Ok(Session {
        guide: id,
        recorder,
    })
}

pub fn stop(session: Session, sessions: &Arc<Sessions>, inbox: &Inbox) {
    let guide = session.guide.clone();
    let draining = sessions.attach_to(None);
    drop(session);
    if !draining {
        return inbox.push(Msg::Capture(Capture::Finished { guide }));
    }
    let (inbox, sessions) = (inbox.clone(), sessions.clone());
    let _ = std::thread::Builder::new()
        .name("openscribe-drain".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(
                openscribe_core::capture::DRAIN_MS + 250,
            ));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !sessions.settled() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            inbox.push(Msg::Capture(Capture::Finished { guide }));
        });
}

fn deliver(inbox: &Inbox, media: &Path, guide: &Id, titled: &AtomicBool, action: Action) {
    if !action.app.is_empty() && !titled.swap(true, Ordering::SeqCst) {
        inbox.push(Msg::Retitle {
            guide: guide.clone(),
            title: format!("How to use {}", action.app),
            only_if: PLACEHOLDER_TITLE.into(),
        });
    }
    match step(media, &action) {
        Ok(step) => inbox.push(Msg::Capture(Capture::Step {
            guide: guide.clone(),
            step,
        })),
        Err(e) => inbox.push(Msg::Error(format!("Couldn't save a recorded step: {e}"))),
    }
}

pub fn event(action: &Action) -> Event {
    let e = &action.element;
    let (tag, role, kind) = match e.role {
        Role::Button => ("button", "", ""),
        Role::Link => ("a", "link", ""),
        Role::CheckBox => ("input", "checkbox", "checkbox"),
        Role::Radio => ("input", "radio", "radio"),
        Role::Tab => ("", "tab", ""),
        Role::MenuItem => ("", "menuitem", ""),
        Role::ListItem => ("", "option", ""),
        Role::ComboBox => ("select", "", ""),
        Role::TextField if e.sensitive && e.name.to_lowercase().contains("pass") => {
            ("input", "textbox", "password")
        }
        Role::TextField if action.kind == Kind::Input && e.value.is_none() && !e.sensitive => {
            ("input", "textbox", "multiline")
        }
        Role::TextField => ("input", "textbox", "text"),
        Role::TextArea => ("textarea", "textbox", "multiline"),
        Role::Other => ("", "", ""),
    };
    Event {
        kind: match action.kind {
            Kind::Click => EventKind::Click,
            Kind::Input => EventKind::Input,
            Kind::Key => EventKind::Key,
        },
        target: Target {
            tag: tag.into(),
            role: role.into(),
            r#type: kind.into(),
            label: e.name.clone(),
            sensitive: e.sensitive,
            ..Target::default()
        },
        value: e.value.clone().unwrap_or_default(),
        key: action.key.clone().unwrap_or_default(),
        url: String::new(),
        page_title: action.app.clone(),
    }
}

fn redactions(shot: Option<&openscribe_native::Shot>, private_target: Option<Rect>) -> Vec<Rect> {
    let mut out: Vec<Rect> = shot.map_or_else(Vec::new, |s| {
        s.masks
            .iter()
            .map(|&[x, y, w, h]| Rect { x, y, w, h })
            .collect()
    });
    if let Some(t) = private_target
        && !out.iter().any(|r| {
            (r.x - t.x).abs() < 1e-4
                && (r.y - t.y).abs() < 1e-4
                && (r.w - t.w).abs() < 1e-4
                && (r.h - t.h).abs() < 1e-4
        })
    {
        out.push(t);
    }
    out
}

pub fn step(media: &Path, action: &Action) -> Result<Step, String> {
    let target = action
        .shot
        .as_ref()
        .and_then(|s| s.target)
        .map(|[x, y, w, h]| Rect { x, y, w, h });
    let private = action.element.sensitive && action.element.role.is_text();
    let shot = action
        .shot
        .as_ref()
        .filter(|_| !private || target.is_some());
    make_step(
        media,
        StepParts {
            event: &event(action),
            image: shot.map(|s| s.jpeg.as_slice()),
            click: shot.and_then(|s| s.click),
            target,
            redactions: redactions(shot, target.filter(|_| private)),
            at: Some(action.at),
        },
    )
}

#[cfg(test)]
mod tests {
    use openscribe_native::{Element, Shot};

    use super::*;

    fn action(kind: Kind, role: Role, name: &str) -> Action {
        Action {
            at: 1,
            kind,
            element: Element {
                role,
                name: name.into(),
                ..Element::default()
            },
            key: None,
            app: "Ledger".into(),
            shot: None,
        }
    }

    #[test]
    fn native_actions_read_like_browser_steps() {
        let text = |a: &Action| openscribe_core::describe::describe(&event(a));
        assert_eq!(
            text(&action(Kind::Click, Role::Button, "Save")),
            "Click **Save**"
        );
        assert_eq!(
            text(&action(Kind::Click, Role::MenuItem, "Export…")),
            "Click **Export…**"
        );
        assert_eq!(
            text(&action(Kind::Click, Role::CheckBox, "Remember me")),
            "Toggle **Remember me**"
        );
        let mut typed = action(Kind::Input, Role::TextField, "Amount");
        typed.element.value = Some("120".into());
        assert_eq!(text(&typed), "Type \"120\" into **Amount**");
        let mut secret = action(Kind::Input, Role::TextField, "Password");
        secret.element.sensitive = true;
        assert_eq!(text(&secret), "Enter your password into **Password**");
        assert_eq!(
            text(&action(Kind::Input, Role::TextArea, "Notes")),
            "Type in **Notes**"
        );
        assert_eq!(
            text(&action(Kind::Input, Role::TextField, "Note")),
            "Type in **Note**"
        );
        let mut card = action(Kind::Input, Role::TextField, "Card number");
        card.element.sensitive = true;
        assert_eq!(text(&card), "Enter your details into **Card number**");
        let mut key = action(Kind::Key, Role::Other, "");
        key.key = Some("Ctrl+S".into());
        assert_eq!(text(&key), "Press **Ctrl+S**");
    }

    #[test]
    fn screenshots_and_click_positions_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(8, 8, image::Rgb([9, 9, 9]))
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let mut a = action(Kind::Click, Role::Button, "Save");
        a.shot = Some(Shot {
            jpeg: jpeg.into_inner(),
            click: Some((0.25, 0.5)),
            target: Some([0.1, 0.2, 0.3, 0.1]),
            ..Shot::default()
        });
        let s = step(dir.path(), &a).unwrap();
        assert_eq!(s.click, Some((0.25, 0.5)));
        assert_eq!(
            s.target,
            Some(Rect {
                x: 0.1,
                y: 0.2,
                w: 0.3,
                h: 0.1
            })
        );
        assert!(dir.path().join(s.image.unwrap()).exists());

        let mut card = action(Kind::Input, Role::TextField, "Card number");
        card.element.sensitive = true;
        let mut white = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(40, 40, image::Rgb([255, 255, 255]))
            .write_to(&mut white, image::ImageFormat::Jpeg)
            .unwrap();
        card.shot = Some(Shot {
            jpeg: white.into_inner(),
            click: None,
            target: Some([0.25, 0.25, 0.5, 0.5]),
            ..Shot::default()
        });
        let s = step(dir.path(), &card).unwrap();
        let stored = image::open(dir.path().join(s.image.unwrap()))
            .unwrap()
            .to_rgb8();
        assert!(stored.get_pixel(20, 20).0.iter().all(|c| *c < 120));
        assert!(stored.get_pixel(2, 2).0.iter().all(|c| *c > 200));
        card.shot.as_mut().unwrap().target = None;
        assert!(step(dir.path(), &card).unwrap().image.is_none());
    }
}
