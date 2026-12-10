use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub type Id = String;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MediaName(String);

impl TryFrom<String> for MediaName {
    type Error = String;

    fn try_from(name: String) -> Result<MediaName, String> {
        let valid = name.split_once('.').is_some_and(|(stem, ext)| {
            stem.len() == 32
                && stem.bytes().all(|b| b.is_ascii_hexdigit())
                && matches!(ext, "png" | "jpg")
        });
        if valid {
            Ok(MediaName(name))
        } else {
            Err(format!("not a media file name: {name}"))
        }
    }
}

impl From<MediaName> for String {
    fn from(name: MediaName) -> String {
        name.0
    }
}

impl AsRef<std::path::Path> for MediaName {
    fn as_ref(&self) -> &std::path::Path {
        std::path::Path::new(&self.0)
    }
}

impl std::ops::Deref for MediaName {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn new_id() -> Id {
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    h.write_u128(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    format!("{:016x}", h.finish())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Action,
    Tip,
    Alert,
    Heading,
}

impl StepKind {
    pub fn as_str(self) -> &'static str {
        match self {
            StepKind::Action => "action",
            StepKind::Tip => "tip",
            StepKind::Alert => "alert",
            StepKind::Heading => "heading",
        }
    }
    pub fn parse(s: &str) -> StepKind {
        match s {
            "tip" => StepKind::Tip,
            "alert" => StepKind::Alert,
            "heading" => StepKind::Heading,
            _ => StepKind::Action,
        }
    }
}

/// A rectangle in a screenshot, as fractions of its width and height (0 to 1), so it stays
/// put whatever size the screenshot is drawn at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn clamped(self) -> Rect {
        let x = self.x.clamp(0.0, 1.0);
        let y = self.y.clamp(0.0, 1.0);
        Rect {
            x,
            y,
            w: self.w.clamp(0.0, 1.0 - x),
            h: self.h.clamp(0.0, 1.0 - y),
        }
    }
    pub fn from_corners(a: (f32, f32), b: (f32, f32)) -> Rect {
        Rect {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            w: (a.0 - b.0).abs(),
            h: (a.1 - b.1).abs(),
        }
        .clamped()
    }
    pub fn is_empty(self) -> bool {
        self.w <= 0.002 || self.h <= 0.002
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: Id,
    pub kind: StepKind,
    pub text: String,
    /// Content-addressed file name in the media folder.
    pub image: Option<MediaName>,
    /// Where the click landed, as fractions of the screenshot.
    pub click: Option<(f32, f32)>,
    /// The clicked element's box, as fractions of the screenshot.
    pub target: Option<Rect>,
    pub redactions: Vec<Rect>,
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
}

impl Step {
    pub fn new(kind: StepKind, text: impl Into<String>) -> Step {
        Step {
            id: new_id(),
            kind,
            text: text.into(),
            image: None,
            click: None,
            target: None,
            redactions: Vec::new(),
            url: None,
            at: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    pub id: Id,
    pub title: String,
    pub description: String,
    pub steps: Vec<Step>,
    pub tags: Vec<String>,
    pub created: i64,
    pub updated: i64,
    pub recording: bool,
}

impl Guide {
    pub fn new(title: impl Into<String>) -> Guide {
        let t = now();
        Guide {
            id: new_id(),
            title: title.into(),
            description: String::new(),
            steps: Vec::new(),
            tags: Vec::new(),
            created: t,
            updated: t,
            recording: false,
        }
    }
    pub fn action_count(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| s.kind == StepKind::Action)
            .count()
    }
    pub fn cover(&self) -> Option<&Step> {
        self.steps.iter().find(|s| s.image.is_some())
    }
    pub fn step_number(&self, index: usize) -> Option<usize> {
        let step = self.steps.get(index)?;
        (step.kind == StepKind::Action).then(|| {
            self.steps[..=index]
                .iter()
                .filter(|s| s.kind == StepKind::Action)
                .count()
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SopStatus {
    Draft,
    InReview,
    Approved,
    Archived,
}

impl SopStatus {
    pub const ALL: [SopStatus; 4] = [
        SopStatus::Draft,
        SopStatus::InReview,
        SopStatus::Approved,
        SopStatus::Archived,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SopStatus::Draft => "Draft",
            SopStatus::InReview => "In review",
            SopStatus::Approved => "Approved",
            SopStatus::Archived => "Archived",
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            SopStatus::Draft => "draft",
            SopStatus::InReview => "in_review",
            SopStatus::Approved => "approved",
            SopStatus::Archived => "archived",
        }
    }
    pub fn parse(s: &str) -> SopStatus {
        match s {
            "in_review" => SopStatus::InReview,
            "approved" => SopStatus::Approved,
            "archived" => SopStatus::Archived,
            _ => SopStatus::Draft,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SectionBody {
    Text(String),
    Guides(Vec<Id>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: Id,
    pub title: String,
    pub body: SectionBody,
}

impl Section {
    pub fn text(title: impl Into<String>, body: impl Into<String>) -> Section {
        Section {
            id: new_id(),
            title: title.into(),
            body: SectionBody::Text(body.into()),
        }
    }
    pub fn procedure(guides: Vec<Id>) -> Section {
        Section {
            id: new_id(),
            title: "Procedure".into(),
            body: SectionBody::Guides(guides),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Revision {
    pub version: String,
    pub date: i64,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sop {
    pub id: Id,
    pub title: String,
    pub code: String,
    pub owner: String,
    pub department: String,
    pub status: SopStatus,
    pub version: String,
    pub review_months: u32,
    pub sections: Vec<Section>,
    pub revisions: Vec<Revision>,
    pub created: i64,
    pub updated: i64,
}

impl Sop {
    pub fn next_review(&self) -> Option<i64> {
        let approved = self
            .revisions
            .iter()
            .rev()
            .find(|r| r.note.starts_with("Approved"))?;
        (self.review_months > 0)
            .then(|| approved.date + i64::from(self.review_months) * 30 * 86_400)
    }
    pub fn guide_ids(&self) -> impl Iterator<Item = &Id> {
        self.sections.iter().flat_map(|s| match &s.body {
            SectionBody::Guides(ids) => ids.as_slice(),
            SectionBody::Text(_) => &[],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    Bug,
    Idea,
    Question,
}

impl FeedbackKind {
    pub const ALL: [FeedbackKind; 3] = [
        FeedbackKind::Bug,
        FeedbackKind::Idea,
        FeedbackKind::Question,
    ];
    pub fn label(self) -> &'static str {
        match self {
            FeedbackKind::Bug => "Bug",
            FeedbackKind::Idea => "Idea",
            FeedbackKind::Question => "Question",
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            FeedbackKind::Bug => "bug",
            FeedbackKind::Idea => "idea",
            FeedbackKind::Question => "question",
        }
    }
    pub fn parse(s: &str) -> FeedbackKind {
        match s {
            "idea" => FeedbackKind::Idea,
            "question" => FeedbackKind::Question,
            _ => FeedbackKind::Bug,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feedback {
    pub id: Id,
    pub kind: FeedbackKind,
    pub title: String,
    pub body: String,
    #[serde(alias = "context")]
    pub screen: String,
    pub diagnostics: Option<String>,
    pub resolved: bool,
    pub created: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub guides: Vec<Guide>,
    pub sops: Vec<Sop>,
    pub feedback: Vec<Feedback>,
}

impl Library {
    pub fn guide(&self, id: &str) -> Option<&Guide> {
        self.guides.iter().find(|g| g.id == id)
    }
    pub fn guide_mut(&mut self, id: &str) -> Option<&mut Guide> {
        self.guides.iter_mut().find(|g| g.id == id)
    }
    pub fn sop(&self, id: &str) -> Option<&Sop> {
        self.sops.iter().find(|s| s.id == id)
    }
    pub fn sop_mut(&mut self, id: &str) -> Option<&mut Sop> {
        self.sops.iter_mut().find(|s| s.id == id)
    }
    pub fn sops_using(&self, guide: &str) -> Vec<&Sop> {
        self.sops
            .iter()
            .filter(|s| s.guide_ids().any(|g| g == guide))
            .collect()
    }
}

/// "just now", "5 min ago", "3 h ago", "2 d ago", or the date.
pub fn ago(then: i64, now: i64) -> String {
    let d = (now - then).max(0);
    match d {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", d / 60),
        3600..86_400 => format!("{} h ago", d / 3600),
        86_400..604_800 => format!("{} d ago", d / 86_400),
        _ => date(then),
    }
}

/// `YYYY-MM-DD` (UTC) for a Unix time.
pub fn date(t: i64) -> String {
    let days = t.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_ages() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_798_675_200), "2026-12-31");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 300), "5 min ago");
        assert_eq!(ago(0, 7200), "2 h ago");
        assert_eq!(ago(0, 3 * 86_400), "3 d ago");
        assert_eq!(ago(0, 30 * 86_400), "1970-01-01");
    }

    #[test]
    fn step_numbers_skip_tips() {
        let mut g = Guide::new("g");
        g.steps = vec![
            Step::new(StepKind::Action, "a"),
            Step::new(StepKind::Tip, "t"),
            Step::new(StepKind::Action, "b"),
        ];
        assert_eq!(g.step_number(0), Some(1));
        assert_eq!(g.step_number(1), None);
        assert_eq!(g.step_number(2), Some(2));
        assert_eq!(g.action_count(), 2);
    }

    #[test]
    fn rects_normalise() {
        let r = Rect::from_corners((0.75, 0.875), (0.25, 1.5));
        assert_eq!(
            r,
            Rect {
                x: 0.25,
                y: 0.875,
                w: 0.5,
                h: 0.125
            }
        );
        assert!(Rect::from_corners((0.5, 0.5), (0.5, 0.6)).is_empty());
        assert_ne!(new_id(), new_id());
    }
}
