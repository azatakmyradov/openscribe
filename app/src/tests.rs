use std::sync::mpsc::{Receiver, channel};

use openscribe_core::capture::Capture;
use openscribe_core::model::{FeedbackKind, Guide, SectionBody, Step, StepKind};

use crate::state::{App, Field, Modal, Screen, init};
use crate::worker::{Cmd, Msg};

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

    s.handle(Msg::Capture(Capture::Step { guide: id.clone(), step: Step::new(StepKind::Action, "Click **Invite**") }));
    s.handle(Msg::Capture(Capture::Finished { guide: id.clone() }));

    let g = s.lib.guide(&id).unwrap();
    assert!(!g.recording);
    assert_eq!(g.steps.len(), 1);
    assert_eq!(s.notice.as_ref().unwrap().title, "Guide ready");
    let saves = sent(&rx).into_iter().filter(|c| matches!(c, Cmd::SaveGuide(_))).count();
    assert_eq!(saves, 3);
}

#[test]
fn report_needs_a_title_then_saves_with_diagnostics() {
    let (mut s, rx) = app();
    s.go(Screen::Sops);
    s.open_report(FeedbackKind::Idea);
    s.submit_report();
    let Some(Modal::Report(r)) = &mut s.modal else { panic!("report dialog closed without a title") };
    assert!(r.tried);
    r.title = rune::TextEdit::new("Bulk export");
    s.submit_report();

    assert!(s.modal.is_none());
    let f = &s.lib.feedback[0];
    assert_eq!(f.kind, FeedbackKind::Idea);
    assert_eq!(f.context, "SOPs");
    assert!(f.diagnostics.as_deref().is_some_and(|d| d.contains("starting")));
    assert!(sent(&rx).iter().any(|c| matches!(c, Cmd::SaveFeedback(x) if x.id == f.id)));
}

#[test]
fn editing_commits_on_navigation_and_trims() {
    let (mut s, _rx) = app();
    s.new_guide();
    let Screen::Guide(id) = s.screen.clone() else { panic!("new guide not opened") };
    assert!(s.is_editing(&Field::GuideTitle));
    s.editing.as_mut().unwrap().edit = rune::TextEdit::new("  Invite a teammate  ");
    s.go(Screen::Guides);
    assert!(s.editing.is_none());
    assert_eq!(s.lib.guide(&id).unwrap().title, "Invite a teammate");
}

#[test]
fn deleting_a_guide_removes_it_from_sop_procedures() {
    let (mut s, rx) = app();
    s.new_guide();
    let Screen::Guide(id) = s.screen.clone() else { panic!("new guide not opened") };
    s.open_new_sop(vec![id.clone()]);
    s.create_sop();
    let Screen::Sop(sop) = s.screen.clone() else { panic!("SOP not opened") };
    assert_eq!(s.lib.sop(&sop).unwrap().guide_ids().cloned().collect::<Vec<_>>(), vec![id.clone()]);
    sent(&rx);

    s.delete_guide(&id);
    assert!(s.lib.guide(&id).is_none());
    let left: Vec<_> = s.lib.sop(&sop).unwrap().sections.iter().filter_map(|x| match &x.body {
        SectionBody::Guides(ids) => Some(ids.clone()),
        SectionBody::Text(_) => None,
    }).collect();
    assert!(left.iter().all(Vec::is_empty));
    let cmds = sent(&rx);
    assert!(cmds.iter().any(|c| matches!(c, Cmd::SaveSop(x) if x.id == sop)));
    assert!(cmds.iter().any(|c| matches!(c, Cmd::DeleteGuide(x) if *x == id)));
}

#[test]
fn redactions_ignore_slivers() {
    let (mut s, _rx) = app();
    s.new_guide();
    let Screen::Guide(id) = s.screen.clone() else { panic!("new guide not opened") };
    let step = s.lib.guide(&id).unwrap().steps[0].id.clone();
    s.add_redaction(&id, &step, openscribe_core::model::Rect { x: 0.1, y: 0.1, w: 0.001, h: 0.3 });
    s.add_redaction(&id, &step, openscribe_core::model::Rect { x: 0.1, y: 0.1, w: 0.2, h: 0.3 });
    assert_eq!(s.lib.guide(&id).unwrap().steps[0].redactions.len(), 1);
    s.clear_redactions(&id, &step);
    assert!(s.lib.guide(&id).unwrap().steps[0].redactions.is_empty());
}
