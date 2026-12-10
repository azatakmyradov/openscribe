#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Anywhere,
    InApp,
}

pub struct Shortcut {
    pub scope: Scope,
    /// The chord `rune` registers for a global shortcut.
    pub chord: Option<&'static str>,
    pub keys: &'static [&'static str],
    pub what: &'static str,
}

const MAC: bool = cfg!(target_os = "macos");

pub const RECORD: &str = "mod+alt+r";
pub const PAUSE: &str = "mod+alt+p";
pub const SHOW: &str = "mod+alt+o";

const fn pick(
    mac: &'static [&'static str],
    other: &'static [&'static str],
) -> &'static [&'static str] {
    if MAC { mac } else { other }
}

pub static ALL: &[Shortcut] = &[
    Shortcut {
        scope: Scope::Anywhere,
        chord: Some(RECORD),
        keys: pick(&["⌥", "⌘", "R"], &["Ctrl", "Alt", "R"]),
        what: "Start or stop recording",
    },
    Shortcut {
        scope: Scope::Anywhere,
        chord: Some(PAUSE),
        keys: pick(&["⌥", "⌘", "P"], &["Ctrl", "Alt", "P"]),
        what: "Pause or resume recording",
    },
    Shortcut {
        scope: Scope::Anywhere,
        chord: Some(SHOW),
        keys: pick(&["⌥", "⌘", "O"], &["Ctrl", "Alt", "O"]),
        what: "Show OpenScribe",
    },
    Shortcut {
        scope: Scope::InApp,
        chord: None,
        keys: pick(&["⌘", "N"], &["Ctrl", "N"]),
        what: "New guide",
    },
    Shortcut {
        scope: Scope::InApp,
        chord: None,
        keys: pick(&["⌘", "R"], &["Ctrl", "R"]),
        what: "Record a workflow",
    },
    Shortcut {
        scope: Scope::InApp,
        chord: None,
        keys: pick(&["⌘", "F"], &["Ctrl", "F"]),
        what: "Search guides",
    },
    Shortcut {
        scope: Scope::InApp,
        chord: None,
        keys: pick(&["⌘", "1 – 3"], &["Ctrl", "1 – 3"]),
        what: "Guides, SOPs, Feedback",
    },
    Shortcut {
        scope: Scope::InApp,
        chord: None,
        keys: pick(&["⌘", ","], &["Ctrl", ","]),
        what: "Settings",
    },
    Shortcut {
        scope: Scope::InApp,
        chord: None,
        keys: pick(&["⌘", "["], &["Alt", "←"]),
        what: "Back",
    },
    Shortcut {
        scope: Scope::InApp,
        chord: None,
        keys: pick(&["⇧", "⌘", "F"], &["Ctrl", "Shift", "F"]),
        what: "Report an issue",
    },
    Shortcut {
        scope: Scope::InApp,
        chord: None,
        keys: pick(&["⌘", "/"], &["Ctrl", "/"]),
        what: "Show these shortcuts",
    },
];

pub fn label(keys: &[&str]) -> String {
    keys.join(if MAC { "" } else { "+" })
}

pub fn global(chord: &str) -> String {
    ALL.iter()
        .find(|s| s.chord == Some(chord))
        .map_or_else(String::new, |s| label(s.keys))
}
