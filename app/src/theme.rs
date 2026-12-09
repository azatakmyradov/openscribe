use rune::color::hex;
use rune::{Color, Icon};
use rune_kit::{Kit, PaletteSeed};

pub fn kit(dark: bool) -> Kit {
    let c = |s: &str| hex(s).unwrap_or(Color::BLACK);
    let seed = if dark {
        PaletteSeed { bg: c("#0f0f12"), fg: c("#ededf0"), accent: c("#8b85ff") }
    } else {
        PaletteSeed { bg: c("#fbfbfc"), fg: c("#18181b"), accent: c("#4f46e5") }
    };
    Kit::from_palette(seed)
}

pub fn accent(dark: bool) -> Color {
    hex(if dark { "#8b85ff" } else { "#4f46e5" }).unwrap_or(Color::BLACK)
}

pub fn accent_soft(dark: bool) -> Color {
    accent(dark).alpha(if dark { 0.18 } else { 0.10 })
}

pub fn recording() -> Color {
    hex("#e5484d").unwrap_or(Color::BLACK)
}

macro_rules! icon {
    ($id:ident, $name:literal, $body:literal) => {
        pub static $id: Icon = Icon { name: $name, view: 16.0, body: $body };
    };
}

icon!(HOME, "os-home", r#"<path d="M2.75 7L8 2.75L13.25 7V13.25H9.75V9.75H6.25V13.25H2.75Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/>"#);
icon!(GUIDE, "os-guide", r#"<rect x="3" y="2.25" width="10" height="11.5" rx="1.75" stroke="currentColor" stroke-width="1.25" fill="none"/><path d="M5.75 5.5H10.25M5.75 8H10.25M5.75 10.5H8.25" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>"#);
icon!(SOP, "os-sop", r#"<rect x="3" y="3" width="10" height="10.75" rx="1.75" stroke="currentColor" stroke-width="1.25" fill="none"/><path d="M6 2.25H10V4H6Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/><path d="M5.75 9L7.25 10.5L10.25 7.25" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(FEEDBACK, "os-feedback", r#"<path d="M2.75 4.25C2.75 3.42 3.42 2.75 4.25 2.75H11.75C12.58 2.75 13.25 3.42 13.25 4.25V9.75C13.25 10.58 12.58 11.25 11.75 11.25H6.5L3.75 13.5V11.25C3.2 11.25 2.75 10.8 2.75 10.25Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/>"#);
icon!(SETTINGS, "os-settings", r#"<path d="M3 5H13M3 11H13" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/><circle cx="6" cy="5" r="1.6" fill="currentColor"/><circle cx="10.5" cy="11" r="1.6" fill="currentColor"/>"#);
icon!(RECORD, "os-record", r#"<circle cx="8" cy="8" r="5.25" stroke="currentColor" stroke-width="1.25" fill="none"/><circle cx="8" cy="8" r="2.5" fill="currentColor"/>"#);
icon!(PAUSE, "os-pause", r#"<path d="M5.75 3.75V12.25M10.25 3.75V12.25" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" fill="none"/>"#);
icon!(PLAY, "os-play", r#"<path d="M5 3.6V12.4C5 12.8 5.45 13.05 5.8 12.83L12.4 8.43C12.7 8.23 12.7 7.77 12.4 7.57L5.8 3.17C5.45 2.95 5 3.2 5 3.6Z" fill="currentColor"/>"#);
icon!(STOP, "os-stop", r#"<rect x="4" y="4" width="8" height="8" rx="1.5" fill="currentColor"/>"#);
icon!(SHIELD, "os-shield", r#"<path d="M8 2.25L13 4.25V7.75C13 10.6 10.9 12.9 8 13.75C5.1 12.9 3 10.6 3 7.75V4.25L8 2.25Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/><path d="M5.9 8L7.3 9.4L10.1 6.6" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(BUG, "os-bug", r#"<rect x="4.75" y="4.75" width="6.5" height="8.5" rx="3.25" stroke="currentColor" stroke-width="1.25" fill="none"/><path d="M8 7.5V13M2.5 9H4.75M11.25 9H13.5M3 5.5L4.9 6.5M13 5.5L11.1 6.5M3.25 12.75L5 11.75M12.75 12.75L11 11.75M6 4.75V4.25C6 3.15 6.9 2.25 8 2.25S10 3.15 10 4.25V4.75" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" fill="none"/>"#);
icon!(IMAGE, "os-image", r#"<rect x="2.25" y="3" width="11.5" height="10" rx="1.75" stroke="currentColor" stroke-width="1.25" fill="none"/><circle cx="6" cy="6.5" r="1.1" fill="currentColor"/><path d="M2.75 11.5L6 8.75L8.5 10.75L10.5 9L13.25 11.25" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/>"#);
icon!(TRASH, "os-trash", r#"<path d="M3 4.5H13M6.25 4.5V3.25H9.75V4.5M4.25 4.5L4.85 12.6C4.9 13.2 5.4 13.75 6 13.75H10C10.6 13.75 11.1 13.2 11.15 12.6L11.75 4.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(UP, "os-up", r#"<path d="M8 12.75V3.5M4.25 7.25L8 3.5L11.75 7.25" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(DOWN, "os-down", r#"<path d="M8 3.25V12.5M4.25 8.75L8 12.5L11.75 8.75" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(EXPORT, "os-export", r#"<path d="M8 2.75V9.75M5 6.75L8 9.75L11 6.75M3 10.5V12.25C3 12.8 3.45 13.25 4 13.25H12C12.55 13.25 13 12.8 13 12.25V10.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(TIP, "os-tip", r#"<path d="M6 11.25H10M6.5 13.5H9.5M5.75 9.5C4.65 8.75 4 7.6 4 6.25C4 4.1 5.8 2.5 8 2.5S12 4.1 12 6.25C12 7.6 11.35 8.75 10.25 9.5V11.25H5.75Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/>"#);
icon!(ALERT, "os-alert", r#"<path d="M7.1 3.1C7.5 2.4 8.5 2.4 8.9 3.1L13.6 11.4C14 12.1 13.5 13 12.7 13H3.3C2.5 13 2 12.1 2.4 11.4Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/><path d="M8 6.25V8.75" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/><circle cx="8" cy="10.85" r=".8" fill="currentColor"/>"#);
icon!(HEADING, "os-heading", r#"<path d="M4 3V13M12 3V13M4 8H12" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);
icon!(REDACT, "os-redact", r#"<rect x="2.25" y="4.25" width="11.5" height="7.5" rx="1.5" stroke="currentColor" stroke-width="1.25" fill="none"/><path d="M4.5 9.5L7 6.5M7.5 9.5L10 6.5M10.5 9.5L12 7.75" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>"#);
icon!(LINK, "os-link", r#"<path d="M9.75 2.75H13.25V6.25M13 3L7.75 8.25M11.5 9.25V12C11.5 12.69 10.94 13.25 10.25 13.25H4C3.31 13.25 2.75 12.69 2.75 12V5.75C2.75 5.06 3.31 4.5 4 4.5H6.75" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(PLUG, "os-plug", r#"<path d="M5.75 2.5V5M10.25 2.5V5M4 5H12V7.25C12 9.46 10.21 11.25 8 11.25S4 9.46 4 7.25ZM8 11.25V13.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(BACK, "os-back", r#"<path d="M12.75 8H3.5M7.25 4.25L3.5 8L7.25 11.75" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#);
icon!(MORE, "os-more", r#"<circle cx="3.75" cy="8" r="1.15" fill="currentColor"/><circle cx="8" cy="8" r="1.15" fill="currentColor"/><circle cx="12.25" cy="8" r="1.15" fill="currentColor"/>"#);
icon!(DUPLICATE, "os-duplicate", r#"<rect x="5.25" y="5.25" width="8" height="8" rx="1.5" stroke="currentColor" stroke-width="1.25" fill="none"/><path d="M10.75 5.25V4C10.75 3.31 10.19 2.75 9.5 2.75H4C3.31 2.75 2.75 3.31 2.75 4V9.5C2.75 10.19 3.31 10.75 4 10.75H5.25" stroke="currentColor" stroke-width="1.25" fill="none"/>"#);
icon!(PEN, "os-pen", r#"<path d="M10.25 3.25L12.75 5.75L6 12.5L3 13L3.5 10Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/>"#);
icon!(SPARK, "os-spark", r#"<path d="M8 2.25L9.2 6.8L13.75 8L9.2 9.2L8 13.75L6.8 9.2L2.25 8L6.8 6.8Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#);
