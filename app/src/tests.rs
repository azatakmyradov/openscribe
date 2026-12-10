use std::sync::mpsc::{Receiver, channel};

use openscribe_core::capture::Capture;
use openscribe_core::model::{FeedbackKind, Guide, SectionBody, SopStatus, Step, StepKind};

use crate::state::{App, Field, Meta, Modal, Screen, init};
use crate::worker::{Cmd, Desktop, Msg};

fn app() -> (App, Receiver<Cmd>) {
    let mut s = init();
    let (tx, rx) = channel();
    s.worker = Some(tx);
    (s, rx)
}

fn sent(rx: &Receiver<Cmd>) -> Vec<Cmd> {
    rx.try_iter().collect()
}

#[test]
fn capture_flow_builds_and_opens_a_guide() {
    let (mut s, rx) = app();
    let mut g = Guide::new("How to use Acme");
    g.recording = true;
    let id = g.id.clone();
    s.handle(Msg::Capture(Capture::Started(g)));
    assert_eq!(s.screen, Screen::Guide(id.clone()));

    s.handle(Msg::Capture(Capture::Step {
        guide: id.clone(),
        step: Step::new(StepKind::Action, "Click **Invite**"),
    }));
    s.handle(Msg::Capture(Capture::Finished { guide: id.clone() }));

    let g = s.lib.guide(&id).unwrap();
    assert!(!g.recording);
    assert_eq!(g.steps.len(), 1);
    assert_eq!(s.notice.as_ref().unwrap().title, "Guide ready");
    let saves = sent(&rx)
        .into_iter()
        .filter(|c| matches!(c, Cmd::SaveGuide(_)))
        .count();
    assert_eq!(saves, 3);
}

#[test]
fn report_needs_a_title_then_saves_with_diagnostics() {
    let (mut s, rx) = app();
    s.go(Screen::Sops);
    s.open_report(FeedbackKind::Idea);
    s.submit_report();
    let Some(Modal::Report(r)) = &mut s.modal else {
        panic!("report dialog closed without a title")
    };
    assert!(r.tried);
    r.title = rune::TextEdit::new("Bulk export");
    s.submit_report();

    assert!(s.modal.is_none());
    let f = &s.lib.feedback[0];
    assert_eq!(f.kind, FeedbackKind::Idea);
    assert_eq!(f.screen, "SOPs");
    assert!(
        f.diagnostics
            .as_deref()
            .is_some_and(|d| d.contains("starting"))
    );
    assert!(
        sent(&rx)
            .iter()
            .any(|c| matches!(c, Cmd::SaveFeedback(x) if x.id == f.id))
    );
}

#[test]
fn editing_commits_on_navigation_and_trims() {
    let (mut s, _rx) = app();
    s.new_guide();
    let Screen::Guide(id) = s.screen.clone() else {
        panic!("new guide not opened")
    };
    assert!(s.is_editing(&Field::GuideTitle));
    let title = &s.editing.as_ref().unwrap().edit;
    assert_eq!((title.anchor, title.focus), (0, "Untitled guide".len()));
    s.editing.as_mut().unwrap().edit = rune::TextEdit::new("  Invite a teammate  ");
    s.go(Screen::Guides);
    assert!(s.editing.is_none());
    assert_eq!(s.lib.guide(&id).unwrap().title, "Invite a teammate");
}

#[test]
fn deleting_a_guide_removes_it_from_sop_procedures() {
    let (mut s, rx) = app();
    s.new_guide();
    let Screen::Guide(id) = s.screen.clone() else {
        panic!("new guide not opened")
    };
    s.open_new_sop(vec![id.clone()]);
    s.create_sop();
    let Screen::Sop(sop) = s.screen.clone() else {
        panic!("SOP not opened")
    };
    assert_eq!(
        s.lib
            .sop(&sop)
            .unwrap()
            .guide_ids()
            .cloned()
            .collect::<Vec<_>>(),
        vec![id.clone()]
    );
    s.set_sop_status(&sop, SopStatus::Approved);
    sent(&rx);

    s.delete_guide(&id);
    assert!(s.lib.guide(&id).is_none());
    let left: Vec<_> = s
        .lib
        .sop(&sop)
        .unwrap()
        .sections
        .iter()
        .filter_map(|x| match &x.body {
            SectionBody::Guides(ids) => Some(ids.clone()),
            SectionBody::Text(_) => None,
        })
        .collect();
    assert!(left.iter().all(Vec::is_empty));
    assert_eq!(s.lib.sop(&sop).unwrap().status, SopStatus::Draft);
    let cmds = sent(&rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Cmd::SaveSop(x) if x.id == sop))
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Cmd::DeleteGuide(x) if *x == id))
    );
}

#[test]
fn redactions_ignore_slivers() {
    let (mut s, _rx) = app();
    s.new_guide();
    let Screen::Guide(id) = s.screen.clone() else {
        panic!("new guide not opened")
    };
    let step = s.lib.guide(&id).unwrap().steps[0].id.clone();
    s.add_redaction(
        &id,
        &step,
        openscribe_core::model::Rect {
            x: 0.1,
            y: 0.1,
            w: 0.001,
            h: 0.3,
        },
    );
    s.add_redaction(
        &id,
        &step,
        openscribe_core::model::Rect {
            x: 0.1,
            y: 0.1,
            w: 0.2,
            h: 0.3,
        },
    );
    assert_eq!(s.lib.guide(&id).unwrap().steps[0].redactions.len(), 1);
    s.clear_redactions(&id, &step);
    assert!(s.lib.guide(&id).unwrap().steps[0].redactions.is_empty());
}

#[test]
fn editing_an_approved_sop_reopens_it_as_a_draft() {
    let (mut s, rx) = app();
    s.open_new_sop(Vec::new());
    if let Some(Modal::NewSop(n)) = &mut s.modal {
        n.title = rune::TextEdit::new("Refunds");
    }
    s.create_sop();
    let Screen::Sop(id) = s.screen.clone() else {
        panic!("SOP not opened")
    };
    s.set_sop_status(&id, SopStatus::Approved);
    assert_eq!(s.lib.sop(&id).unwrap().version, "1.0");
    sent(&rx);

    s.focus_field(Field::SopMeta(Meta::Owner));
    s.editing.as_mut().unwrap().edit = rune::TextEdit::new("Finance");
    s.commit_edit();
    let sop = s.lib.sop(&id).unwrap();
    assert_eq!(
        (sop.status, sop.version.as_str(), sop.owner.as_str()),
        (SopStatus::Draft, "1.1", "Finance")
    );
    assert!(
        sent(&rx)
            .iter()
            .any(|c| matches!(c, Cmd::SaveSop(x) if x.status == SopStatus::Draft))
    );
    s.set_sop_status(&id, SopStatus::InReview);
    assert_eq!(s.lib.sop(&id).unwrap().status, SopStatus::InReview);
}

#[test]
fn recordings_cut_off_by_a_restart_are_finished() {
    let (mut s, rx) = app();
    let mut g = Guide::new("Half done");
    g.recording = true;
    let id = g.id.clone();
    let dir = tempfile::tempdir().unwrap();
    let (_, mut ready) = crate::worker::open(dir.path()).unwrap();
    ready.lib.guides.push(g);
    s.apply_ready(ready);
    assert!(!s.lib.guide(&id).unwrap().recording);
    assert!(
        sent(&rx)
            .iter()
            .any(|c| matches!(c, Cmd::SaveGuide(x) if x.id == id && !x.recording))
    );
}

#[test]
fn desktop_recordings_take_the_first_apps_name() {
    let (mut s, _rx) = app();
    let mut g = Guide::new(crate::desktop::PLACEHOLDER_TITLE);
    g.recording = true;
    let id = g.id.clone();
    s.handle(Msg::Capture(Capture::Started(g)));
    s.handle(Msg::Desktop(Desktop::Recording {
        guide: id.clone(),
        paused: false,
    }));
    assert_eq!(s.recording(), Some((&id, false)));
    let retitle = |title: &str| Msg::Retitle {
        guide: id.clone(),
        title: title.into(),
        only_if: crate::desktop::PLACEHOLDER_TITLE.into(),
    };
    s.handle(retitle("How to use Ledger"));
    s.handle(retitle("How to use Mail"));
    assert_eq!(s.lib.guide(&id).unwrap().title, "How to use Ledger");
    s.handle(Msg::Desktop(Desktop::Idle));
    assert_eq!(s.recording(), None);
}

#[test]
fn captured_steps_land_in_the_order_they_happened() {
    let (mut s, _rx) = app();
    let g = Guide::new("Mixed");
    let id = g.id.clone();
    s.handle(Msg::Capture(Capture::Started(g)));
    for (text, at) in [("first", 10), ("third", 30), ("second", 20)] {
        let mut step = Step::new(StepKind::Action, text);
        step.at = Some(at);
        s.handle(Msg::Capture(Capture::Step {
            guide: id.clone(),
            step,
        }));
    }
    let texts: Vec<_> = s
        .lib
        .guide(&id)
        .unwrap()
        .steps
        .iter()
        .map(|x| x.text.as_str())
        .collect();
    assert_eq!(texts, ["first", "second", "third"]);
}

#[test]
fn editing_a_guide_reopens_the_approved_sops_that_use_it() {
    let (mut s, _rx) = app();
    s.new_guide();
    let Screen::Guide(guide) = s.screen.clone() else {
        panic!("new guide not opened")
    };
    s.cancel_edit();
    s.open_new_sop(vec![guide.clone()]);
    s.create_sop();
    let Screen::Sop(sop) = s.screen.clone() else {
        panic!("SOP not opened")
    };
    s.set_sop_status(&sop, SopStatus::Approved);
    s.update_guide(&guide, |g| g.steps[0].text = "Click **Send**".into());
    let sop = s.lib.sop(&sop).unwrap();
    assert_eq!(
        (sop.status, sop.version.as_str()),
        (SopStatus::Draft, "1.1")
    );
}

#[test]
fn guides_still_recording_are_not_exported() {
    let (mut s, rx) = app();
    let mut g = Guide::new("Live");
    g.recording = true;
    let id = g.id.clone();
    s.handle(Msg::Capture(Capture::Started(g)));
    sent(&rx);
    s.export_guide(&id, openscribe_core::export::Format::Html);
    assert!(!sent(&rx).iter().any(|c| matches!(c, Cmd::ExportGuide(..))));
    s.handle(Msg::Capture(Capture::Step {
        guide: id.clone(),
        step: Step::new(StepKind::Action, "Click **Save**"),
    }));
    s.handle(Msg::Capture(Capture::Finished { guide: id.clone() }));
    s.export_guide(&id, openscribe_core::export::Format::Html);
    assert!(sent(&rx).iter().any(|c| matches!(c, Cmd::ExportGuide(..))));
}

#[test]
fn a_recording_that_captured_nothing_leaves_no_guide() {
    let (mut s, rx) = app();
    s.go(Screen::Sops);
    let mut g = Guide::new("Desktop recording");
    g.recording = true;
    let id = g.id.clone();
    s.handle(Msg::Capture(Capture::Started(g)));
    assert_eq!(s.screen, Screen::Guide(id.clone()));
    sent(&rx);

    s.handle(Msg::Capture(Capture::Finished { guide: id.clone() }));
    assert!(s.lib.guide(&id).is_none());
    assert_eq!(s.screen, Screen::Sops);
    assert_eq!(s.notice.as_ref().unwrap().title, "Nothing was recorded");
    assert!(
        sent(&rx)
            .iter()
            .any(|c| matches!(c, Cmd::DeleteGuide(x) if *x == id))
    );
}

#[test]
fn a_desktop_session_tracks_its_clock_pause_and_last_step() {
    let (mut s, _rx) = app();
    let mut g = Guide::new("Desktop recording");
    g.recording = true;
    let id = g.id.clone();
    s.handle(Msg::Capture(Capture::Started(g)));
    assert!(s.session.is_none());

    s.handle(Msg::Desktop(Desktop::Recording {
        guide: id.clone(),
        paused: false,
    }));
    assert!(crate::shell::clock(&s).is_some_and(|c| c == "00:00"));
    s.handle(Msg::Capture(Capture::Step {
        guide: id.clone(),
        step: Step::new(StepKind::Action, "Click **Invite**"),
    }));
    s.handle(Msg::Capture(Capture::Step {
        guide: "someone-else".into(),
        step: Step::new(StepKind::Action, "Click **Other**"),
    }));
    assert_eq!(
        s.session.as_ref().and_then(|x| x.last_step.as_deref()),
        Some("Click **Invite**")
    );

    s.handle(Msg::Desktop(Desktop::Recording {
        guide: id.clone(),
        paused: true,
    }));
    let session = s.session.as_ref().unwrap();
    assert!(session.paused_since.is_some());
    let frozen = session.elapsed();
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert_eq!(
        s.session.as_ref().unwrap().elapsed(),
        frozen,
        "the clock stands still while paused"
    );

    s.handle(Msg::Desktop(Desktop::Recording {
        guide: id.clone(),
        paused: false,
    }));
    assert!(s.session.as_ref().unwrap().paused_since.is_none());
    s.handle(Msg::Desktop(Desktop::Idle));
    assert!(s.session.is_none());
}

#[test]
fn clock_reads_minutes_then_hours() {
    use std::time::Duration;
    assert_eq!(crate::state::clock(Duration::from_secs(7)), "00:07");
    assert_eq!(crate::state::clock(Duration::from_secs(61)), "01:01");
    assert_eq!(crate::state::clock(Duration::from_secs(3723)), "1:02:03");
}

#[test]
fn shortcuts_are_listed_once_and_label_cleanly() {
    let mut seen = std::collections::HashSet::new();
    for k in crate::keys::ALL {
        assert!(
            seen.insert(crate::keys::label(k.keys)),
            "{:?} listed twice",
            k.keys
        );
    }
    assert!(!crate::keys::global(crate::keys::RECORD).is_empty());
    assert_ne!(
        crate::keys::global(crate::keys::RECORD),
        crate::keys::global(crate::keys::PAUSE)
    );
}
