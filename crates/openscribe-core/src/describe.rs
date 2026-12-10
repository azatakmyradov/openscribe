use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Target {
    pub tag: String,
    pub role: String,
    pub r#type: String,
    pub label: String,
    pub text: String,
    pub placeholder: String,
    pub name: String,
    pub title: String,
    pub alt: String,
    pub checked: Option<bool>,
    pub sensitive: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Click,
    Input,
    Select,
    Key,
    Navigate,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Event {
    pub kind: EventKind,
    #[serde(default)]
    pub target: Target,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub page_title: String,
}

const MAX_LABEL: usize = 48;

fn tidy(s: &str) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = joined.chars().take(MAX_LABEL).collect();
    if joined.chars().count() > MAX_LABEL {
        out = out.trim_end().to_string();
        out.push('…');
    }
    out.replace("**", "")
}

impl Target {
    pub fn name(&self) -> Option<String> {
        [
            &self.label,
            &self.text,
            &self.alt,
            &self.title,
            &self.placeholder,
            &self.name,
        ]
        .into_iter()
        .map(|s| tidy(s))
        .find(|s| !s.is_empty())
    }

    fn noun(&self) -> &'static str {
        match (self.tag.as_str(), self.role.as_str(), self.r#type.as_str()) {
            (_, "link", _) | ("a", _, _) => "link",
            (_, "tab", _) => "tab",
            (_, "menuitem", _) => "menu item",
            (_, "checkbox", _) | ("input", _, "checkbox") => "checkbox",
            (_, "radio", _) | ("input", _, "radio") => "option",
            ("select", _, _) | (_, "combobox", _) => "dropdown",
            ("textarea", _, _) | ("input", _, _) | (_, "textbox", _) => "field",
            _ => "button",
        }
    }

    fn is_toggle(&self) -> bool {
        matches!(self.noun(), "checkbox") || self.role == "switch"
    }
}

fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or(rest)
        .trim_start_matches("www.")
        .to_string()
}

pub fn describe(e: &Event) -> String {
    let t = &e.target;
    let name = t.name();
    let named = |fallback: &str| {
        name.clone()
            .map_or_else(|| fallback.to_string(), |n| format!("**{n}**"))
    };
    match e.kind {
        EventKind::Click if t.is_toggle() => {
            let verb = match t.checked {
                Some(true) => "Check",
                Some(false) => "Uncheck",
                None => "Toggle",
            };
            format!("{verb} {}", named(&format!("the {}", t.noun())))
        }
        EventKind::Click => match t.noun() {
            "field" => format!("Click the {} field", named("text")),
            "dropdown" => name.as_ref().map_or_else(
                || "Open the dropdown".into(),
                |n| format!("Open the **{n}** dropdown"),
            ),
            noun @ ("link" | "tab" | "menu item" | "option") if name.is_none() => {
                format!("Click the {noun}")
            }
            _ => format!("Click {}", named("here")),
        },
        EventKind::Input if t.r#type == "multiline" => {
            format!("Type in {}", named("the text area"))
        }
        EventKind::Input if t.sensitive => format!(
            "Enter your {} into {}",
            if t.r#type == "password" {
                "password"
            } else {
                "details"
            },
            named("the field")
        ),
        EventKind::Input if e.value.trim().is_empty() => format!("Clear {}", named("the field")),
        EventKind::Input => format!("Type \"{}\" into {}", tidy(&e.value), named("the field")),
        EventKind::Select if t.sensitive || e.value.trim().is_empty() => {
            format!("Choose an option from {}", named("the dropdown"))
        }
        EventKind::Select => match name {
            Some(n) => format!("Select **{}** from **{n}**", tidy(&e.value)),
            None => format!("Select **{}**", tidy(&e.value)),
        },
        EventKind::Key => format!(
            "Press **{}**",
            if e.key.is_empty() { "Enter" } else { &e.key }
        ),
        EventKind::Navigate => {
            let title = tidy(&e.page_title);
            if title.is_empty() {
                format!("Go to {}", host(&e.url))
            } else {
                format!("Go to **{title}** ({})", host(&e.url))
            }
        }
    }
}

pub fn guide_title(page_title: &str, url: &str) -> String {
    let title = tidy(page_title);
    match (title.is_empty(), host(url).is_empty()) {
        (false, _) => format!("How to use {title}"),
        (true, false) => format!("Workflow on {}", host(url)),
        (true, true) => "Untitled guide".into(),
    }
}

/// Splits `**bold**` runs out of a step's text: `(text, bold)` pieces in order.
pub fn spans(text: &str) -> Vec<(&str, bool)> {
    text.split("**")
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| (s, i % 2 == 1))
        .collect()
}

pub fn plain(text: &str) -> String {
    text.replace("**", "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: EventKind, target: Target) -> Event {
        Event {
            kind,
            target,
            value: String::new(),
            key: String::new(),
            url: String::new(),
            page_title: String::new(),
        }
    }

    fn button(text: &str) -> Target {
        Target {
            tag: "button".into(),
            text: text.into(),
            ..Target::default()
        }
    }

    #[test]
    fn clicks() {
        assert_eq!(
            describe(&ev(EventKind::Click, button("  Save\n changes "))),
            "Click **Save changes**"
        );
        assert_eq!(
            describe(&ev(
                EventKind::Click,
                Target {
                    tag: "div".into(),
                    ..Target::default()
                }
            )),
            "Click here"
        );
        let label_wins = Target {
            label: "Close dialog".into(),
            text: "×".into(),
            ..button("")
        };
        assert_eq!(
            describe(&ev(EventKind::Click, label_wins)),
            "Click **Close dialog**"
        );
        assert_eq!(
            describe(&ev(
                EventKind::Click,
                Target {
                    tag: "a".into(),
                    ..Target::default()
                }
            )),
            "Click the link"
        );
        let field = Target {
            tag: "input".into(),
            r#type: "email".into(),
            placeholder: "Email".into(),
            ..Target::default()
        };
        assert_eq!(
            describe(&ev(EventKind::Click, field)),
            "Click the **Email** field"
        );
        let long = "x".repeat(80);
        assert_eq!(
            describe(&ev(EventKind::Click, button(&long))),
            format!("Click **{}…**", "x".repeat(48))
        );
    }

    #[test]
    fn toggles() {
        let cb = |checked| Target {
            tag: "input".into(),
            r#type: "checkbox".into(),
            label: "Remember me".into(),
            checked,
            ..Target::default()
        };
        assert_eq!(
            describe(&ev(EventKind::Click, cb(Some(true)))),
            "Check **Remember me**"
        );
        assert_eq!(
            describe(&ev(EventKind::Click, cb(Some(false)))),
            "Uncheck **Remember me**"
        );
        assert_eq!(
            describe(&ev(EventKind::Click, cb(None))),
            "Toggle **Remember me**"
        );
    }

    #[test]
    fn typing_and_secrets() {
        let field = Target {
            tag: "input".into(),
            label: "Title".into(),
            ..Target::default()
        };
        let mut e = ev(EventKind::Input, field.clone());
        e.value = "Q3 report".into();
        assert_eq!(describe(&e), "Type \"Q3 report\" into **Title**");
        e.value = "  ".into();
        assert_eq!(describe(&e), "Clear **Title**");
        let pw = Target {
            r#type: "password".into(),
            sensitive: true,
            label: "Password".into(),
            ..field
        };
        let mut e = ev(EventKind::Input, pw);
        e.value = "hunter2".into();
        let text = describe(&e);
        assert_eq!(text, "Enter your password into **Password**");
        assert!(!text.contains("hunter2"));
    }

    #[test]
    fn select_key_navigate() {
        let sel = Target {
            tag: "select".into(),
            label: "Country".into(),
            ..Target::default()
        };
        let mut e = ev(EventKind::Select, sel);
        e.value = "Canada".into();
        assert_eq!(describe(&e), "Select **Canada** from **Country**");
        e.value.clear();
        assert_eq!(describe(&e), "Choose an option from **Country**");
        let mut k = ev(EventKind::Key, Target::default());
        k.key = "Enter".into();
        assert_eq!(describe(&k), "Press **Enter**");
        let mut n = ev(EventKind::Navigate, Target::default());
        n.url = "https://www.example.com/a?b".into();
        assert_eq!(describe(&n), "Go to example.com");
        n.page_title = "Dashboard".into();
        assert_eq!(describe(&n), "Go to **Dashboard** (example.com)");
    }

    #[test]
    fn titles_and_spans() {
        assert_eq!(guide_title("Billing", "https://x.io"), "How to use Billing");
        assert_eq!(
            guide_title("", "https://app.x.io/y"),
            "Workflow on app.x.io"
        );
        assert_eq!(guide_title("", ""), "Untitled guide");
        assert_eq!(
            spans("Click **Save** now"),
            vec![("Click ", false), ("Save", true), (" now", false)]
        );
        assert_eq!(plain("Click **Save**"), "Click Save");
        let sneaky = button("a**b");
        assert_eq!(describe(&ev(EventKind::Click, sneaky)), "Click **ab**");
    }
}
