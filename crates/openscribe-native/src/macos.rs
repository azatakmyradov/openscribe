use std::cell::OnceCell;
use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSRunningApplication;
use objc2_application_services::{
    AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElement, AXValue, AXValueType,
    kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFMachPort, CFNumber, CFRetained, CFRunLoop, CFString, CFType,
    CGPoint, CGRect, CGSize, kCFRunLoopCommonModes, kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType, CGPreflightScreenCaptureAccess,
    CGRectMakeWithDictionaryRepresentation, CGRequestScreenCaptureAccess,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID, kCGWindowBounds,
    kCGWindowLayer, kCGWindowOwnerPID,
};

use crate::{Bounds, Element, Key, Permission, Raw, Role, Shot};

const MESSAGING_TIMEOUT_SECONDS: f32 = 0.25;
const MAX_PARENT_STEPS: usize = 3;
const MAX_TEXT: usize = 4096;
const PASSTHROUGH_ROLES: [&str; 4] = ["AXStaticText", "AXImage", "AXGroup", "AXUnknown"];
const TAP_FAILED: &str = "OpenScribe needs Accessibility access to record clicks. Allow it in System Settings → Privacy & Security → Accessibility.";

pub fn granted(p: Permission) -> bool {
    match p {
        Permission::Accessibility => unsafe { AXIsProcessTrusted() },
        Permission::ScreenRecording => CGPreflightScreenCaptureAccess(),
    }
}

pub fn request(p: Permission) {
    match p {
        Permission::Accessibility => {
            let prompt: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
            let options = CFDictionary::<CFString, CFBoolean>::from_slices(
                &[prompt],
                &[CFBoolean::new(true)],
            );
            unsafe { AXIsProcessTrustedWithOptions(Some(options.as_ref())) };
        }
        Permission::ScreenRecording => {
            CGRequestScreenCaptureAccess();
        }
    }
}

pub fn open_settings(p: Permission) {
    let pane = match p {
        Permission::Accessibility => "Privacy_Accessibility",
        Permission::ScreenRecording => "Privacy_ScreenCapture",
    };
    let _ = std::process::Command::new("open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?{pane}"
        ))
        .spawn();
}

pub struct Backend {
    system: CFRetained<AXUIElement>,
}

impl Backend {
    pub fn new() -> Result<Backend, String> {
        let system = unsafe { AXUIElement::new_system_wide() };
        unsafe { system.set_messaging_timeout(MESSAGING_TIMEOUT_SECONDS) };
        Ok(Backend { system })
    }
}

impl crate::Backend for Backend {
    type Handle = CFRetained<AXUIElement>;

    fn element_at(&self, x: f64, y: f64) -> Option<(Element, CFRetained<AXUIElement>)> {
        let mut out: *const AXUIElement = ptr::null();
        let error = unsafe {
            self.system
                .copy_element_at_position(x as f32, y as f32, NonNull::from(&mut out))
        };
        if error != AXError::Success {
            return None;
        }
        let hit = unsafe { CFRetained::from_raw(NonNull::new(out.cast_mut())?) };
        resolve(hit)
    }

    fn focused(&self) -> Option<(Element, CFRetained<AXUIElement>)> {
        let element = attribute(&self.system, "AXFocusedUIElement")?
            .downcast::<AXUIElement>()
            .ok()?;
        Some((describe(&element)?, element))
    }

    fn read(&self, handle: &CFRetained<AXUIElement>) -> Option<Element> {
        describe(handle)
    }

    fn app_name(&self, pid: u32) -> String {
        autoreleasepool(|_| {
            NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)
                .and_then(|app| app.localizedName())
                .map(|name| name.to_string())
                .unwrap_or_default()
        })
    }

    fn capture(&self, x: f64, y: f64, target: Option<Bounds>) -> Option<Shot> {
        crate::shot::capture(x, y, target)
    }

    fn owner_at(&self, x: f64, y: f64) -> Option<u32> {
        let options =
            CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
        let windows = CGWindowListCopyWindowInfo(options, kCGNullWindowID)?;
        let windows = unsafe { windows.cast_unchecked::<CFDictionary<CFString, CFType>>() };
        windows
            .iter()
            .filter(|window| number(window, unsafe { kCGWindowLayer }) == Some(0))
            .find_map(|window| {
                let bounds = window
                    .get(unsafe { kCGWindowBounds })?
                    .downcast::<CFDictionary>()
                    .ok()?;
                let mut rect = CGRect::default();
                if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut rect) } {
                    return None;
                }
                let inside = x >= rect.origin.x
                    && x < rect.origin.x + rect.size.width
                    && y >= rect.origin.y
                    && y < rect.origin.y + rect.size.height;
                if !inside {
                    return None;
                }
                number(&window, unsafe { kCGWindowOwnerPID })
                    .and_then(|pid| u32::try_from(pid).ok())
                    .filter(|pid| *pid != 0)
            })
    }
}

fn number(dictionary: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<i64> {
    dictionary.get(key)?.downcast::<CFNumber>().ok()?.as_i64()
}

fn resolve(hit: CFRetained<AXUIElement>) -> Option<(Element, CFRetained<AXUIElement>)> {
    let element = describe(&hit)?;
    let hit_role = string_attribute(&hit, "AXRole").unwrap_or_default();
    if !PASSTHROUGH_ROLES.contains(&hit_role.as_str()) {
        return Some((element, hit));
    }
    let mut current = hit.clone();
    for _ in 0..MAX_PARENT_STEPS {
        let Some(parent) =
            attribute(&current, "AXParent").and_then(|p| p.downcast::<AXUIElement>().ok())
        else {
            break;
        };
        if let Some(found) = describe(&parent)
            && found.role != Role::Other
        {
            return Some((found, parent));
        }
        current = parent;
    }
    Some((element, hit))
}

fn attribute(element: &AXUIElement, name: &str) -> Option<CFRetained<CFType>> {
    let key = CFString::from_str(name);
    let mut out: *const CFType = ptr::null();
    let error = unsafe { element.copy_attribute_value(&key, NonNull::from(&mut out)) };
    if error != AXError::Success {
        return None;
    }
    NonNull::new(out.cast_mut()).map(|value| unsafe { CFRetained::from_raw(value) })
}

fn string_attribute(element: &AXUIElement, name: &str) -> Option<String> {
    attribute(element, name)?
        .downcast::<CFString>()
        .ok()
        .map(|s| s.to_string())
}

fn text_attribute(element: &AXUIElement, name: &str) -> Option<String> {
    string_attribute(element, name)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn ax_value<T: Default>(element: &AXUIElement, name: &str, kind: AXValueType) -> Option<T> {
    let value = attribute(element, name)?.downcast::<AXValue>().ok()?;
    let mut out = T::default();
    let ok = unsafe { value.value(kind, NonNull::from(&mut out).cast::<c_void>()) };
    ok.then_some(out)
}

fn role_of(role: &str, subrole: &str) -> Role {
    match role {
        "AXButton" | "AXMenuButton" => Role::Button,
        "AXPopUpButton" | "AXComboBox" => Role::ComboBox,
        "AXLink" => Role::Link,
        "AXCheckBox" => Role::CheckBox,
        "AXRadioButton" if subrole == "AXTabButton" => Role::Tab,
        "AXRadioButton" => Role::Radio,
        "AXMenuItem" | "AXMenuBarItem" => Role::MenuItem,
        "AXRow" | "AXCell" | "AXOutlineRow" => Role::ListItem,
        "AXTextField" | "AXSearchField" => Role::TextField,
        "AXTextArea" => Role::TextArea,
        _ => Role::Other,
    }
}

fn is_secure(subrole: &str) -> bool {
    subrole == "AXSecureTextField"
}

fn capped(mut text: String) -> String {
    if let Some((end, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(end);
    }
    text
}

fn name_of(element: &AXUIElement, ax_role: &str) -> String {
    text_attribute(element, "AXTitle")
        .or_else(|| text_attribute(element, "AXDescription"))
        .or_else(|| {
            let title = attribute(element, "AXTitleUIElement")?
                .downcast::<AXUIElement>()
                .ok()?;
            text_attribute(&title, "AXTitle").or_else(|| text_attribute(&title, "AXValue"))
        })
        .or_else(|| text_attribute(element, "AXPlaceholderValue"))
        .or_else(|| text_attribute(element, "AXHelp"))
        .or_else(|| {
            if ax_role == "AXStaticText" {
                text_attribute(element, "AXValue")
            } else {
                None
            }
        })
        .unwrap_or_default()
}

fn describe(element: &AXUIElement) -> Option<Element> {
    let mut pid: i32 = 0;
    if unsafe { element.pid(NonNull::from(&mut pid)) } != AXError::Success {
        return None;
    }
    let ax_role = string_attribute(element, "AXRole").unwrap_or_default();
    let subrole = string_attribute(element, "AXSubrole").unwrap_or_default();
    let role = role_of(&ax_role, &subrole);
    let sensitive = is_secure(&subrole);
    let value = if role.is_text() && !sensitive {
        Some(capped(
            string_attribute(element, "AXValue").unwrap_or_default(),
        ))
    } else {
        None
    };
    let checked = if role == Role::CheckBox {
        attribute(element, "AXValue")
            .and_then(|v| v.downcast::<CFNumber>().ok())
            .and_then(|n| n.as_i64())
            .and_then(|n| match n {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            })
    } else {
        None
    };
    let origin = ax_value::<CGPoint>(element, "AXPosition", AXValueType::CGPoint);
    let size = ax_value::<CGSize>(element, "AXSize", AXValueType::CGSize);
    let bounds = match (origin, size) {
        (Some(o), Some(s)) if s.width > 0.0 && s.height > 0.0 => Some(Bounds {
            x: o.x,
            y: o.y,
            w: s.width,
            h: s.height,
        }),
        _ => None,
    };
    Some(Element {
        role,
        name: name_of(element, &ax_role),
        value,
        sensitive,
        checked,
        bounds,
        pid: pid as u32,
    })
}

struct TapState {
    tx: Sender<Raw>,
    port: OnceCell<CFRetained<CFMachPort>>,
}

unsafe extern "C-unwind" fn tap_callback(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    let state = unsafe { &*(user_info as *const TapState) };
    let event_ref = unsafe { event.as_ref() };
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        if let Some(port) = state.port.get() {
            CGEvent::tap_enable(port, true);
        }
    } else if kind == CGEventType::LeftMouseDown {
        let at = CGEvent::location(Some(event_ref));
        let _ = state.tx.send(Raw::Down {
            x: at.x,
            y: at.y,
            at: std::time::Instant::now(),
        });
    } else if kind == CGEventType::KeyDown
        && CGEvent::integer_value_field(Some(event_ref), CGEventField::KeyboardEventAutorepeat) == 0
    {
        let keycode =
            CGEvent::integer_value_field(Some(event_ref), CGEventField::KeyboardEventKeycode);
        if let Some(key) = key_for(keycode, CGEvent::flags(Some(event_ref))) {
            let _ = state.tx.send(Raw::Key(key, std::time::Instant::now()));
        }
    }
    event.as_ptr()
}

fn key_for(keycode: i64, flags: CGEventFlags) -> Option<Key> {
    match keycode {
        36 | 76 => return Some(Key::Enter),
        48 => return Some(Key::Tab),
        _ => {}
    }
    if !flags.contains(CGEventFlags::MaskCommand) {
        return None;
    }
    let control = flags.contains(CGEventFlags::MaskControl);
    let option = flags.contains(CGEventFlags::MaskAlternate);
    let shift = flags.contains(CGEventFlags::MaskShift);
    let label = key_label(keycode)?;
    if !control && !option && matches!(label, "C" | "V" | "X" | "A" | "Z") {
        return None;
    }
    let mut combo = String::new();
    if control {
        combo.push('⌃');
    }
    if option {
        combo.push('⌥');
    }
    if shift {
        combo.push('⇧');
    }
    combo.push('⌘');
    combo.push_str(label);
    Some(Key::Combo(combo))
}

fn key_label(keycode: i64) -> Option<&'static str> {
    Some(match keycode {
        0 => "A",
        1 => "S",
        2 => "D",
        3 => "F",
        4 => "H",
        5 => "G",
        6 => "Z",
        7 => "X",
        8 => "C",
        9 => "V",
        11 => "B",
        12 => "Q",
        13 => "W",
        14 => "E",
        15 => "R",
        16 => "Y",
        17 => "T",
        18 => "1",
        19 => "2",
        20 => "3",
        21 => "4",
        22 => "6",
        23 => "5",
        24 => "=",
        25 => "9",
        26 => "7",
        27 => "-",
        28 => "8",
        29 => "0",
        30 => "]",
        31 => "O",
        32 => "U",
        33 => "[",
        34 => "I",
        35 => "P",
        37 => "L",
        38 => "J",
        39 => "'",
        40 => "K",
        41 => ";",
        42 => "\\",
        43 => ",",
        44 => "/",
        45 => "N",
        46 => "M",
        47 => ".",
        50 => "`",
        122 => "F1",
        120 => "F2",
        99 => "F3",
        118 => "F4",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        100 => "F8",
        101 => "F9",
        109 => "F10",
        103 => "F11",
        111 => "F12",
        _ => return None,
    })
}

struct RunLoopHandle(CFRetained<CFRunLoop>);

unsafe impl Send for RunLoopHandle {}
unsafe impl Sync for RunLoopHandle {}

pub struct Hook {
    run_loop: RunLoopHandle,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Hook {
    pub fn start(tx: Sender<Raw>) -> Result<Hook, String> {
        let stopping = Arc::new(AtomicBool::new(false));
        let thread_stopping = stopping.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<RunLoopHandle, String>>();
        let thread = std::thread::Builder::new()
            .name("openscribe-input-tap".into())
            .spawn(move || run_tap(tx, ready_tx, &thread_stopping))
            .map_err(|e| e.to_string())?;
        match ready_rx
            .recv()
            .unwrap_or_else(|_| Err("The input tap stopped while starting.".into()))
        {
            Ok(run_loop) => Ok(Hook {
                run_loop,
                stopping,
                thread: Some(thread),
            }),
            Err(e) => {
                let _ = thread.join();
                Err(e)
            }
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        self.run_loop.0.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run_tap(tx: Sender<Raw>, ready: Sender<Result<RunLoopHandle, String>>, stopping: &AtomicBool) {
    let state = Box::new(TapState {
        tx,
        port: OnceCell::new(),
    });
    let mask = (1u64 << CGEventType::LeftMouseDown.0) | (1u64 << CGEventType::KeyDown.0);
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            mask,
            Some(tap_callback),
            &*state as *const TapState as *mut c_void,
        )
    };
    let Some(port) = port else {
        let _ = ready.send(Err(TAP_FAILED.into()));
        return;
    };
    let source = CFMachPort::new_run_loop_source(None, Some(&port), 0);
    let (Some(source), Some(run_loop)) = (source, CFRunLoop::current()) else {
        port.invalidate();
        let _ = ready.send(Err(TAP_FAILED.into()));
        return;
    };
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    CGEvent::tap_enable(&port, true);
    let _ = state.port.set(port.clone());
    let _ = ready.send(Ok(RunLoopHandle(run_loop.clone())));
    drop(ready);
    while !stopping.load(Ordering::SeqCst) {
        CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 1.0, false);
    }
    CGEvent::tap_enable(&port, false);
    run_loop.remove_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    port.invalidate();
    drop(state);
}

pub fn notches() -> Vec<crate::Notch> {
    let Some(mtm) = objc2::MainThreadMarker::new().filter(|_| objc2::available!(macos = 12.0))
    else {
        return Vec::new();
    };
    let screens = objc2_app_kit::NSScreen::screens(mtm);
    // AppKit counts up from the bottom of the first screen; the rest of OpenScribe counts down.
    let Some(first) = screens.firstObject() else {
        return Vec::new();
    };
    let base = first.frame().origin.y + first.frame().size.height;
    screens
        .iter()
        .filter_map(|screen| {
            let top = screen.safeAreaInsets().top;
            let (frame, left, right) = (
                screen.frame(),
                screen.auxiliaryTopLeftArea(),
                screen.auxiliaryTopRightArea(),
            );
            if top <= 0.0 || left.size.width <= 0.0 || right.size.width <= 0.0 {
                return None;
            }
            let start = left.origin.x + left.size.width;
            Some(crate::Notch {
                screen: Bounds {
                    x: frame.origin.x,
                    y: base - (frame.origin.y + frame.size.height),
                    w: frame.size.width,
                    h: frame.size.height,
                },
                left: start - frame.origin.x,
                width: (right.origin.x - start).max(0.0),
                height: top,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = 1;
    const C: i64 = 8;
    const COMMAND: CGEventFlags = CGEventFlags::MaskCommand;

    fn named(text: &str) -> Option<Key> {
        Some(Key::Combo(text.into()))
    }

    #[test]
    fn enter_and_tab_need_no_modifier() {
        let none = CGEventFlags::empty();
        assert_eq!(key_for(36, none), Some(Key::Enter));
        assert_eq!(key_for(76, none), Some(Key::Enter));
        assert_eq!(key_for(48, none), Some(Key::Tab));
    }

    #[test]
    fn command_combos_are_labelled() {
        assert_eq!(key_for(S, COMMAND), named("⌘S"));
        assert_eq!(key_for(S, COMMAND | CGEventFlags::MaskShift), named("⇧⌘S"));
        let all = COMMAND
            | CGEventFlags::MaskControl
            | CGEventFlags::MaskAlternate
            | CGEventFlags::MaskShift;
        assert_eq!(key_for(96, all), named("⌃⌥⇧⌘F5"));
        assert_eq!(
            key_for(
                S,
                COMMAND | CGEventFlags::MaskControl | CGEventFlags::MaskAlternate
            ),
            named("⌃⌥⌘S")
        );
        assert_eq!(key_for(18, COMMAND), named("⌘1"));
    }

    #[test]
    fn keys_without_command_are_ignored() {
        assert_eq!(key_for(S, CGEventFlags::empty()), None);
        assert_eq!(key_for(S, CGEventFlags::MaskShift), None);
        assert_eq!(
            key_for(S, CGEventFlags::MaskControl | CGEventFlags::MaskAlternate),
            None
        );
    }

    #[test]
    fn clipboard_and_undo_shortcuts_are_skipped() {
        for keycode in [8, 9, 7, 0, 6] {
            assert_eq!(key_for(keycode, COMMAND), None, "keycode {keycode}");
        }
        assert_eq!(key_for(6, COMMAND | CGEventFlags::MaskShift), None);
        assert_eq!(
            key_for(C, COMMAND | CGEventFlags::MaskAlternate),
            named("⌥⌘C")
        );
        assert_eq!(
            key_for(C, COMMAND | CGEventFlags::MaskControl),
            named("⌃⌘C")
        );
    }

    #[test]
    fn unknown_keycodes_are_ignored() {
        assert_eq!(key_for(53, COMMAND), None);
        assert_eq!(key_label(53), None);
    }

    #[test]
    fn key_labels() {
        assert_eq!(key_label(0), Some("A"));
        assert_eq!(key_label(S), Some("S"));
        assert_eq!(key_label(29), Some("0"));
        assert_eq!(key_label(22), Some("6"));
        assert_eq!(key_label(23), Some("5"));
        assert_eq!(key_label(122), Some("F1"));
        assert_eq!(key_label(111), Some("F12"));
        assert_eq!(key_label(44), Some("/"));
    }

    #[test]
    fn roles_follow_ax_roles() {
        assert_eq!(role_of("AXButton", ""), Role::Button);
        assert_eq!(role_of("AXMenuButton", ""), Role::Button);
        assert_eq!(role_of("AXPopUpButton", ""), Role::ComboBox);
        assert_eq!(role_of("AXComboBox", ""), Role::ComboBox);
        assert_eq!(role_of("AXLink", ""), Role::Link);
        assert_eq!(role_of("AXCheckBox", ""), Role::CheckBox);
        assert_eq!(role_of("AXRadioButton", "AXTabButton"), Role::Tab);
        assert_eq!(role_of("AXRadioButton", ""), Role::Radio);
        assert_eq!(role_of("AXMenuItem", ""), Role::MenuItem);
        assert_eq!(role_of("AXMenuBarItem", ""), Role::MenuItem);
        assert_eq!(role_of("AXRow", ""), Role::ListItem);
        assert_eq!(role_of("AXCell", ""), Role::ListItem);
        assert_eq!(role_of("AXTextField", ""), Role::TextField);
        assert_eq!(role_of("AXSearchField", ""), Role::TextField);
        assert_eq!(role_of("AXTextArea", ""), Role::TextArea);
        assert_eq!(role_of("AXGroup", ""), Role::Other);
        assert_eq!(role_of("AXWebArea", ""), Role::Other);
    }

    #[test]
    fn secure_text_fields_are_sensitive() {
        assert_eq!(role_of("AXTextField", "AXSecureTextField"), Role::TextField);
        assert!(is_secure("AXSecureTextField"));
        assert!(!is_secure("AXSearchField"));
        assert!(!is_secure(""));
    }

    #[test]
    fn long_text_is_capped() {
        assert_eq!(capped("short".into()), "short");
        assert_eq!(capped("x".repeat(MAX_TEXT)).len(), MAX_TEXT);
        assert_eq!(capped("é".repeat(MAX_TEXT + 10)).chars().count(), MAX_TEXT);
    }
}
