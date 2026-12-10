use crate::model::{Feedback, FeedbackKind, new_id, now};

pub fn new(
    kind: FeedbackKind,
    title: &str,
    body: &str,
    screen: &str,
    diagnostics: Option<String>,
) -> Feedback {
    Feedback {
        id: new_id(),
        kind,
        title: title.trim().into(),
        body: body.trim().into(),
        screen: screen.into(),
        diagnostics,
        resolved: false,
        created: now(),
    }
}

/// What helps reproduce a bug, and nothing from the user's guides.
pub fn diagnostics(screen: &str, guides: usize, sops: usize, capture: &str) -> String {
    format!(
        "OpenScribe {}\nOS: {} ({})\nScreen: {screen}\nLibrary: {guides} guides, {sops} SOPs\nCapture server: {capture}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

pub fn markdown(f: &Feedback) -> String {
    let mut out = format!("**{}** · reported from {}\n\n", f.kind.label(), f.screen);
    out.push_str(if f.body.is_empty() {
        "_No details given._"
    } else {
        &f.body
    });
    if let Some(d) = &f.diagnostics {
        out.push_str("\n\n<details><summary>Diagnostics</summary>\n\n```\n");
        out.push_str(d);
        out.push_str("\n```\n</details>");
    }
    out
}

fn label(kind: FeedbackKind) -> &'static str {
    match kind {
        FeedbackKind::Bug => "bug",
        FeedbackKind::Idea => "enhancement",
        FeedbackKind::Question => "question",
    }
}

/// `owner/repo`, or None for anything that isn't one.
pub fn parse_repo(repo: &str) -> Option<(&str, &str)> {
    let repo = repo
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let (owner, name) = repo.split_once('/')?;
    let ok = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    (ok(owner) && ok(name)).then_some((owner, name))
}

pub fn github_issue_url(repo: &str, f: &Feedback) -> Option<String> {
    let (owner, name) = parse_repo(repo)?;
    let title = format!("[{}] {}", f.kind.label(), f.title);
    Some(format!(
        "https://github.com/{owner}/{name}/issues/new?title={}&body={}&labels={}",
        encode(&title),
        encode(&markdown(f)),
        label(f.kind)
    ))
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_reports_saved_with_context() {
        let old = r#"{"id":"a","kind":"bug","title":"t","body":"","context":"Home","diagnostics":null,"resolved":false,"created":0}"#;
        assert_eq!(
            serde_json::from_str::<Feedback>(old).unwrap().screen,
            "Home"
        );
    }

    #[test]
    fn issue_links() {
        let f = new(
            FeedbackKind::Bug,
            "  Export & share fails ",
            "Steps:\n1. Export",
            "Guide editor",
            Some(diagnostics("Guide editor", 3, 1, "listening on 7457")),
        );
        assert_eq!(f.title, "Export & share fails");
        let url = github_issue_url("https://github.com/me/openscribe.git", &f).unwrap();
        assert!(url.starts_with("https://github.com/me/openscribe/issues/new?title=%5BBug%5D%20Export%20%26%20share%20fails&body="));
        assert!(url.ends_with("&labels=bug"));
        assert!(url.contains("Diagnostics"));
        assert!(!url.contains(' ') && !url.contains('\n'));
        assert_eq!(github_issue_url("not a repo", &f), None);
        assert_eq!(github_issue_url("a/b/c", &f), None);
        assert_eq!(parse_repo("me/repo"), Some(("me", "repo")));
    }

    #[test]
    fn markdown_without_details() {
        let f = new(FeedbackKind::Idea, "t", "", "Home", None);
        assert_eq!(
            markdown(&f),
            "**Idea** · reported from Home\n\n_No details given._"
        );
    }
}
