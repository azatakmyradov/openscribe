use openscribe_core::feedback;
use openscribe_core::model::{FeedbackKind, Guide, Library, SopStatus, Step, StepKind, now};
use openscribe_core::sop::{Template, from_template, set_status};

use crate::state::{App, Modal, Permissions, Screen, Server};
use crate::worker::Desktop;

pub fn demo() -> Library {
    let t = now();
    let mut g = Guide::new("Invite a teammate to your workspace");
    g.description = "Give someone access to the workspace with the right role.".into();
    g.steps = vec![
        Step::new(StepKind::Action, "Go to **Settings** (app.example.com)"),
        Step::new(StepKind::Action, "Click **Members**"),
        Step::new(StepKind::Action, "Click **Invite people**"),
        Step::new(
            StepKind::Tip,
            "You can paste a list of emails separated by commas.",
        ),
        Step::new(
            StepKind::Action,
            "Type \"sam@example.com\" into **Email address**",
        ),
        Step::new(StepKind::Action, "Select **Editor** from **Role**"),
        Step::new(StepKind::Action, "Click **Send invite**"),
    ];
    g.updated = t - 600;
    let mut h = Guide::new("Issue a refund in Billing");
    h.steps = vec![
        Step::new(StepKind::Action, "Click **Billing**"),
        Step::new(
            StepKind::Alert,
            "Refunds over $500 need a manager's approval.",
        ),
        Step::new(StepKind::Action, "Click **Refund**"),
    ];
    h.updated = t - 7200;
    let mut sop = from_template(Template::Standard, "Customer refunds", &[h.id.clone()]);
    sop.code = "SOP-014".into();
    sop.owner = "Dana Ortiz".into();
    sop.department = "Support".into();
    set_status(&mut sop, SopStatus::InReview);
    let mut onboarding =
        from_template(Template::Onboarding, "New hire onboarding", &[g.id.clone()]);
    onboarding.owner = "People Ops".into();
    set_status(&mut onboarding, SopStatus::Approved);
    let fb = vec![
        feedback::new(
            FeedbackKind::Bug,
            "Export toast hides the sidebar footer",
            "When I export a guide the toast covers the Settings row for a few seconds.",
            "Guide editor",
            Some(feedback::diagnostics(
                "Guide editor",
                2,
                2,
                "listening on 127.0.0.1:7457",
            )),
        ),
        feedback::new(
            FeedbackKind::Idea,
            "Drag to reorder steps",
            "",
            "Guide editor",
            None,
        ),
    ];
    Library {
        guides: vec![g, h],
        sops: vec![sop, onboarding],
        feedback: fb,
    }
}

fn load(s: &mut App) {
    if let Some(dir) = std::env::var_os("OPENSCRIBE_DATA")
        && let Ok((_, ready)) = crate::worker::open(std::path::Path::new(&dir))
    {
        s.apply_ready(ready);
    } else {
        s.lib = demo();
        s.loaded = true;
        s.token = "3f9a0c1d2b7e4a5f8c6d9e0a1b2c3d4e".into();
    }
    s.server = Server::Listening(7457);
    s.desktop_supported = true;
}

fn mac_permissions(s: &mut App) {
    s.permissions_needed = true;
    s.permissions = Permissions {
        accessibility: true,
        screen_recording: false,
    };
}

fn first_guide(s: &App) -> Screen {
    s.lib
        .guides
        .first()
        .map_or(Screen::Guides, |g| Screen::Guide(g.id.clone()))
}

fn first_sop(s: &App) -> Screen {
    s.lib
        .sops
        .first()
        .map_or(Screen::Sops, |x| Screen::Sop(x.id.clone()))
}

type Scene = (&'static str, fn(&mut App));

pub static SCENES: &[Scene] = &[
    ("guides", |s| {
        load(s);
        s.screen = Screen::Guides;
    }),
    ("guide", |s| {
        load(s);
        s.screen = first_guide(s);
    }),
    ("redact", |s| {
        load(s);
        s.screen = first_guide(s);
        s.redacting_step = s
            .lib
            .guides
            .first()
            .and_then(|g| g.steps.iter().find(|x| x.image.is_some()))
            .map(|x| x.id.clone());
    }),
    ("sops", |s| {
        load(s);
        s.screen = Screen::Sops;
    }),
    ("sop", |s| {
        load(s);
        s.screen = first_sop(s);
    }),
    ("feedback", |s| {
        load(s);
        s.screen = Screen::Feedback;
    }),
    ("report", |s| {
        load(s);
        s.screen = first_guide(s);
        s.open_report(FeedbackKind::Bug);
    }),
    ("new-sop", |s| {
        load(s);
        s.screen = Screen::Sops;
        let g = s
            .lib
            .guides
            .first()
            .map(|g| vec![g.id.clone()])
            .unwrap_or_default();
        s.open_new_sop(g);
    }),
    ("connect", |s| {
        load(s);
        s.modal = Some(Modal::Connect);
    }),
    ("settings", |s| {
        load(s);
        mac_permissions(s);
        s.screen = Screen::Settings;
    }),
    ("recording", |s| {
        load(s);
        s.screen = first_guide(s);
        if let Screen::Guide(id) = &s.screen {
            s.desktop = Desktop::Recording {
                guide: id.clone(),
                paused: false,
            };
            let mut session = crate::state::Session::new();
            session.started -= std::time::Duration::from_secs(83);
            session.last_step = Some("Click \"Save\"".into());
            s.session = Some(session);
        }
    }),
    ("permissions", |s| {
        load(s);
        mac_permissions(s);
        s.modal = Some(Modal::Permissions);
    }),
    ("shortcuts", |s| {
        load(s);
        s.modal = Some(Modal::Shortcuts);
    }),
    ("empty", |s| {
        s.loaded = true;
        s.server = Server::Listening(7457);
    }),
];
