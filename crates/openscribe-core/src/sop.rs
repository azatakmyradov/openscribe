use crate::model::{Id, Revision, Section, Sop, SopStatus, new_id, now};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Standard,
    Quick,
    Onboarding,
}

impl Template {
    pub const ALL: [Template; 3] = [Template::Standard, Template::Quick, Template::Onboarding];
    pub fn label(self) -> &'static str {
        match self {
            Template::Standard => "Standard SOP",
            Template::Quick => "Quick procedure",
            Template::Onboarding => "Onboarding",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Template::Standard => "Purpose, scope, roles, steps",
            Template::Quick => "One task, as a checklist",
            Template::Onboarding => "Set someone up, week one",
        }
    }
}

pub fn from_template(template: Template, title: &str, guides: &[Id]) -> Sop {
    let procedure = Section::procedure(guides.to_vec());
    let sections = match template {
        Template::Standard => vec![
            Section::text("Purpose", "Why this procedure exists and what it achieves."),
            Section::text(
                "Scope",
                "Who and what this procedure covers, and what it doesn't.",
            ),
            Section::text(
                "Roles & responsibilities",
                "- **Owner:** keeps this SOP current.\n- **Performer:** follows the procedure.",
            ),
            Section::text(
                "Prerequisites",
                "Access, tools and information needed before starting.",
            ),
            procedure,
            Section::text("References", "Related policies, systems and documents."),
        ],
        Template::Quick => vec![
            Section::text("When to use this", "The situation this procedure is for."),
            Section::text(
                "Before you start",
                "- Access you need\n- Information to have ready",
            ),
            procedure,
        ],
        Template::Onboarding => vec![
            Section::text(
                "Welcome",
                "What the new starter will be able to do by the end.",
            ),
            Section::text("Accounts & access", "- Email\n- Chat\n- Core systems"),
            procedure,
            Section::text(
                "First week",
                "- Day 1: setup\n- Day 2–3: shadowing\n- Day 4–5: first task",
            ),
            Section::text("Who to ask", "Names or channels for help."),
        ],
    };
    let t = now();
    Sop {
        id: new_id(),
        title: title.into(),
        code: String::new(),
        owner: String::new(),
        department: String::new(),
        status: SopStatus::Draft,
        version: "0.1".into(),
        review_months: 12,
        sections,
        revisions: vec![Revision {
            version: "0.1".into(),
            date: t,
            note: "Created".into(),
        }],
        created: t,
        updated: t,
    }
}

/// Moves an SOP through its workflow and records the change. Approving bumps the major version
/// (0.3 → 1.0, 1.2 → 2.0); sending an approved SOP back to draft starts the next minor one.
pub fn set_status(sop: &mut Sop, status: SopStatus) {
    if sop.status == status {
        return;
    }
    let (major, minor) = parse_version(&sop.version);
    let (note, version) = match status {
        SopStatus::Approved => ("Approved".to_string(), format!("{}.0", major + 1)),
        SopStatus::Draft if sop.status == SopStatus::Approved => (
            "Reopened for edits".into(),
            format!("{major}.{}", minor + 1),
        ),
        SopStatus::InReview => ("Sent for review".into(), sop.version.clone()),
        SopStatus::Archived => ("Archived".into(), sop.version.clone()),
        SopStatus::Draft => ("Back to draft".into(), sop.version.clone()),
    };
    sop.status = status;
    sop.version = version.clone();
    sop.updated = now();
    sop.revisions.push(Revision {
        version,
        date: sop.updated,
        note,
    });
}

fn parse_version(v: &str) -> (u32, u32) {
    let mut parts = v.split('.').map(|p| p.trim().parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

pub fn add_text_section(sop: &mut Sop, title: &str) -> Id {
    let s = Section::text(title, "");
    let id = s.id.clone();
    sop.sections.push(s);
    sop.updated = now();
    id
}

pub fn move_section(sop: &mut Sop, index: usize, up: bool) {
    let to = if up {
        index.checked_sub(1)
    } else {
        Some(index + 1)
    };
    if let Some(to) = to.filter(|&t| t < sop.sections.len()) {
        sop.sections.swap(index, to);
        sop.updated = now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SectionBody;

    #[test]
    fn templates_have_one_procedure() {
        for t in Template::ALL {
            let sop = from_template(t, "x", &["g1".into()]);
            let procs: Vec<_> = sop
                .sections
                .iter()
                .filter(|s| matches!(s.body, SectionBody::Guides(_)))
                .collect();
            assert_eq!(procs.len(), 1, "{t:?}");
            assert_eq!(sop.guide_ids().collect::<Vec<_>>(), vec!["g1"]);
            assert_eq!(sop.status, SopStatus::Draft);
        }
    }

    #[test]
    fn workflow_versions() {
        let mut sop = from_template(Template::Quick, "x", &[]);
        assert_eq!(sop.next_review(), None);
        set_status(&mut sop, SopStatus::InReview);
        assert_eq!(sop.version, "0.1");
        set_status(&mut sop, SopStatus::Approved);
        assert_eq!(sop.version, "1.0");
        assert!(sop.next_review().unwrap() > sop.updated);
        set_status(&mut sop, SopStatus::Approved);
        assert_eq!(sop.revisions.len(), 3);
        set_status(&mut sop, SopStatus::Draft);
        assert_eq!(sop.version, "1.1");
        set_status(&mut sop, SopStatus::Approved);
        assert_eq!(sop.version, "2.0");
        let notes: Vec<_> = sop.revisions.iter().map(|r| r.note.as_str()).collect();
        assert_eq!(
            notes,
            [
                "Created",
                "Sent for review",
                "Approved",
                "Reopened for edits",
                "Approved"
            ]
        );
    }

    #[test]
    fn sections_move() {
        let mut sop = from_template(Template::Quick, "x", &[]);
        let first = sop.sections[0].title.clone();
        move_section(&mut sop, 0, true);
        assert_eq!(sop.sections[0].title, first);
        move_section(&mut sop, 0, false);
        assert_eq!(sop.sections[1].title, first);
        let id = add_text_section(&mut sop, "Notes");
        assert_eq!(sop.sections.last().unwrap().id, id);
        let last = sop.sections.len() - 1;
        move_section(&mut sop, last, false);
        assert_eq!(sop.sections.last().unwrap().id, id);
    }
}
