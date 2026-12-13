use std::mem::ManuallyDrop;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{CloseHandle, HINSTANCE, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTogglePattern, IUIAutomationTreeWalker, IUIAutomationValuePattern,
    ToggleState_Off, ToggleState_On, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_DataItemControlTypeId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_HyperlinkControlTypeId,
    UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId,
    UIA_SplitButtonControlTypeId, UIA_TabItemControlTypeId, UIA_TextPatternId, UIA_TogglePatternId,
    UIA_TreeItemControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_F1, VK_F24, VK_MENU, VK_RETURN, VK_RMENU, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GA_ROOT, GetAncestor, GetMessageW, GetWindowThreadProcessId, HHOOK,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
    WindowFromPoint,
};
use windows::core::{Interface, PWSTR};

use crate::{Bounds, Element, Key, Permission, Raw, Role, Shot};

const MAX_PARENT_STEPS: usize = 3;
const MAX_TEXT: usize = 4096;
const UIA_TIMEOUT_MS: u32 = 500;

pub fn granted(_: Permission) -> bool {
    true
}

pub fn request(_: Permission) {}

pub fn open_settings(_: Permission) {}

pub struct Backend {
    automation: ManuallyDrop<IUIAutomation>,
    walker: ManuallyDrop<IUIAutomationTreeWalker>,
    owns_com: bool,
}

impl Backend {
    pub fn new() -> Result<Backend, String> {
        let owns_com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let created = unsafe {
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        }
        .and_then(|automation| {
            unsafe { automation.ControlViewWalker() }.map(|walker| (automation, walker))
        });
        match created {
            Ok((automation, walker)) => {
                bound_timeouts(&automation);
                Ok(Backend {
                    automation: ManuallyDrop::new(automation),
                    walker: ManuallyDrop::new(walker),
                    owns_com,
                })
            }
            Err(e) => {
                if owns_com {
                    unsafe { CoUninitialize() };
                }
                Err(format!("Could not start Windows UI Automation: {e}"))
            }
        }
    }

    fn resolve(&self, hit: IUIAutomationElement) -> Option<(Element, IUIAutomationElement)> {
        let element = describe(&hit)?;
        let needs_parent =
            element.role == Role::Other || (element.name.is_empty() && !element.role.is_text());
        if !needs_parent {
            return Some((element, hit));
        }
        let mut current = hit.clone();
        for _ in 0..MAX_PARENT_STEPS {
            let Ok(parent) = (unsafe { self.walker.GetParentElement(&current) }) else {
                break;
            };
            if let Some(found) = describe(&parent)
                && found.role != Role::Other
                && (element.role == Role::Other || !found.name.is_empty())
            {
                return Some((found, parent));
            }
            current = parent;
        }
        Some((element, hit))
    }
}

fn bound_timeouts(automation: &IUIAutomation) {
    if let Ok(bounded) = automation.cast::<IUIAutomation2>() {
        let _ = unsafe { bounded.SetConnectionTimeout(UIA_TIMEOUT_MS) };
        let _ = unsafe { bounded.SetTransactionTimeout(UIA_TIMEOUT_MS) };
    }
}

fn point(x: f64, y: f64) -> POINT {
    POINT {
        x: x.round() as i32,
        y: y.round() as i32,
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        unsafe {
            ManuallyDrop::drop(&mut self.walker);
            ManuallyDrop::drop(&mut self.automation);
            if self.owns_com {
                CoUninitialize();
            }
        }
    }
}

impl crate::Backend for Backend {
    type Handle = IUIAutomationElement;

    fn element_at(&self, x: f64, y: f64) -> Option<(Element, IUIAutomationElement)> {
        let hit = unsafe { self.automation.ElementFromPoint(point(x, y)) }.ok()?;
        self.resolve(hit)
    }

    fn focused(&self) -> Option<(Element, IUIAutomationElement)> {
        let element = unsafe { self.automation.GetFocusedElement() }.ok()?;
        Some((describe(&element)?, element))
    }

    fn read(&self, handle: &IUIAutomationElement) -> Option<Element> {
        describe(handle)
    }

    fn app_name(&self, pid: u32) -> String {
        process_name(pid).unwrap_or_default()
    }

    fn capture(&self, x: f64, y: f64, target: Option<Bounds>) -> Option<Shot> {
        crate::shot::capture(x, y, target)
    }

    fn owner_at(&self, x: f64, y: f64) -> Option<u32> {
        let hit = unsafe { WindowFromPoint(point(x, y)) };
        if hit.is_invalid() {
            return None;
        }
        let root = unsafe { GetAncestor(hit, GA_ROOT) };
        let window = if root.is_invalid() { hit } else { root };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        (pid != 0).then_some(pid)
    }
}

fn control_type(element: &IUIAutomationElement) -> Option<UIA_CONTROLTYPE_ID> {
    unsafe { element.CurrentControlType() }.ok()
}

fn role_for(kind: UIA_CONTROLTYPE_ID, editable_document: bool) -> Role {
    match kind {
        k if k == UIA_ButtonControlTypeId || k == UIA_SplitButtonControlTypeId => Role::Button,
        k if k == UIA_HyperlinkControlTypeId => Role::Link,
        k if k == UIA_CheckBoxControlTypeId => Role::CheckBox,
        k if k == UIA_RadioButtonControlTypeId => Role::Radio,
        k if k == UIA_TabItemControlTypeId => Role::Tab,
        k if k == UIA_MenuItemControlTypeId => Role::MenuItem,
        k if k == UIA_ListItemControlTypeId
            || k == UIA_TreeItemControlTypeId
            || k == UIA_DataItemControlTypeId =>
        {
            Role::ListItem
        }
        k if k == UIA_ComboBoxControlTypeId => Role::ComboBox,
        k if k == UIA_EditControlTypeId => Role::TextField,
        k if k == UIA_DocumentControlTypeId && editable_document => Role::TextArea,
        _ => Role::Other,
    }
}

fn trimmed(text: windows::core::Result<windows::core::BSTR>) -> String {
    text.map(|t| t.display().to_string().trim().to_string())
        .unwrap_or_default()
}

fn value_pattern(element: &IUIAutomationElement) -> Option<IUIAutomationValuePattern> {
    unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }.ok()
}

fn is_writable(pattern: &IUIAutomationValuePattern) -> bool {
    unsafe { pattern.CurrentIsReadOnly() }.is_ok_and(|read_only| !read_only.as_bool())
}

fn describe(element: &IUIAutomationElement) -> Option<Element> {
    let pid = unsafe { element.CurrentProcessId() }.ok()?;
    let kind = control_type(element)?;
    let values = if kind == UIA_EditControlTypeId || kind == UIA_DocumentControlTypeId {
        value_pattern(element)
    } else {
        None
    };
    let editable_document =
        kind == UIA_DocumentControlTypeId && values.as_ref().is_some_and(is_writable);
    let role = role_for(kind, editable_document);
    let mut name = trimmed(unsafe { element.CurrentName() });
    if name.is_empty() {
        name = trimmed(unsafe { element.CurrentHelpText() });
    }
    let sensitive = unsafe { element.CurrentIsPassword() }
        .map(|b| b.as_bool())
        .unwrap_or(false);
    let value = if role.is_text() && !sensitive {
        text_value(element, values.as_ref())
    } else {
        None
    };
    let checked = if role.is_text() {
        None
    } else {
        toggle_state(element)
    };
    let bounds = unsafe { element.CurrentBoundingRectangle() }
        .ok()
        .and_then(|r| {
            let (w, h) = (f64::from(r.right - r.left), f64::from(r.bottom - r.top));
            (w > 0.0 && h > 0.0).then(|| Bounds {
                x: f64::from(r.left),
                y: f64::from(r.top),
                w,
                h,
            })
        });
    Some(Element {
        role,
        name,
        value,
        sensitive,
        checked,
        bounds,
        pid: pid as u32,
    })
}

fn text_value(
    element: &IUIAutomationElement,
    values: Option<&IUIAutomationValuePattern>,
) -> Option<String> {
    if let Some(pattern) = values {
        return unsafe { pattern.CurrentValue() }
            .ok()
            .map(|value| capped(value.display().to_string()));
    }
    let pattern =
        unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }
            .ok()?;
    let range = unsafe { pattern.DocumentRange() }.ok()?;
    unsafe { range.GetText(MAX_TEXT as i32) }
        .ok()
        .map(|text| capped(text.display().to_string()))
}

fn capped(mut text: String) -> String {
    if let Some((end, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(end);
    }
    text
}

fn toggle_state(element: &IUIAutomationElement) -> Option<bool> {
    let pattern =
        unsafe { element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) }
            .ok()?;
    match unsafe { pattern.CurrentToggleState() }.ok()? {
        s if s == ToggleState_On => Some(true),
        s if s == ToggleState_Off => Some(false),
        _ => None,
    }
}

fn process_name(pid: u32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    let queried = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    };
    let _ = unsafe { CloseHandle(process) };
    queried.ok()?;
    let path = String::from_utf16_lossy(&buffer[..len as usize]);
    let stem = Path::new(&path).file_stem()?.to_string_lossy().into_owned();
    Some(friendly_stem(stem))
}

fn friendly_stem(stem: String) -> String {
    let shouting = stem.chars().any(char::is_alphabetic) && !stem.chars().any(char::is_lowercase);
    if !shouting {
        return stem;
    }
    let mut chars = stem.chars();
    chars
        .next()
        .map(|first| {
            first
                .to_uppercase()
                .chain(chars.flat_map(char::to_lowercase))
                .collect()
        })
        .unwrap_or_default()
}

static SINK: Mutex<Option<Sender<Raw>>> = Mutex::new(None);
static HELD_KEY: AtomicU32 = AtomicU32::new(0);

fn emit(raw: Raw) {
    if let Ok(sink) = SINK.lock()
        && let Some(tx) = sink.as_ref()
    {
        let _ = tx.send(raw);
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 as u32 == WM_LBUTTONDOWN {
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if info.flags & LLMHF_INJECTED == 0 {
            emit(Raw::Down {
                x: f64::from(info.pt.x),
                y: f64::from(info.pt.y),
                at: std::time::Instant::now(),
            });
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if !info.flags.contains(LLKHF_INJECTED) {
            match wparam.0 as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    if HELD_KEY.swap(info.vkCode, Ordering::Relaxed) != info.vkCode
                        && let Some(key) = key_for(info.vkCode)
                    {
                        emit(Raw::Key(key, std::time::Instant::now()));
                    }
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    let _ = HELD_KEY.compare_exchange(
                        info.vkCode,
                        0,
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                    );
                }
                _ => {}
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn is_down(vk: u16) -> bool {
    let state = unsafe { GetAsyncKeyState(i32::from(vk)) };
    state < 0
}

fn key_for(vk: u32) -> Option<Key> {
    combo(
        vk,
        is_down(VK_CONTROL.0),
        is_down(VK_MENU.0),
        is_down(VK_SHIFT.0),
        is_down(VK_RMENU.0),
    )
}

fn combo(vk: u32, ctrl: bool, alt: bool, shift: bool, altgr: bool) -> Option<Key> {
    if vk == u32::from(VK_RETURN.0) {
        return Some(Key::Enter);
    }
    if vk == u32::from(VK_TAB.0) {
        return Some(Key::Tab);
    }
    if !ctrl || altgr {
        return None;
    }
    let label = key_label(vk)?;
    if !alt && matches!(label.as_str(), "C" | "V" | "X" | "A" | "Z" | "Y") {
        return None;
    }
    let mut combo = String::from("Ctrl+");
    if alt {
        combo.push_str("Alt+");
    }
    if shift {
        combo.push_str("Shift+");
    }
    combo.push_str(&label);
    Some(Key::Combo(combo))
}

fn key_label(vk: u32) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).map(String::from),
        v if (u32::from(VK_F1.0)..=u32::from(VK_F24.0)).contains(&v) => {
            Some(format!("F{}", v - u32::from(VK_F1.0) + 1))
        }
        _ => None,
    }
}

pub struct Hook {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Hook {
    pub fn start(tx: Sender<Raw>) -> Result<Hook, String> {
        {
            let mut sink = SINK
                .lock()
                .map_err(|_| "Desktop capture is unavailable.".to_string())?;
            if sink.is_some() {
                return Err("Desktop capture is already running.".into());
            }
            *sink = Some(tx);
        }
        HELD_KEY.store(0, Ordering::Relaxed);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let spawned = std::thread::Builder::new()
            .name("openscribe-input-hook".into())
            .spawn(move || run_hooks(ready_tx));
        let thread = match spawned {
            Ok(thread) => thread,
            Err(e) => {
                clear_sink();
                return Err(e.to_string());
            }
        };
        match ready_rx
            .recv()
            .unwrap_or_else(|_| Err("The input hook stopped while starting.".into()))
        {
            Ok(thread_id) => Ok(Hook {
                thread_id,
                thread: Some(thread),
            }),
            Err(e) => {
                let _ = thread.join();
                clear_sink();
                Err(e)
            }
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        clear_sink();
    }
}

fn clear_sink() {
    if let Ok(mut sink) = SINK.lock() {
        sink.take();
    }
}

fn run_hooks(ready: Sender<Result<u32, String>>) {
    let mut msg = MSG::default();
    let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
    let module = unsafe { GetModuleHandleW(None) }
        .ok()
        .map(|m| HINSTANCE(m.0));
    let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0) };
    let keyboard = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0) };
    let (mouse, keyboard) = match (mouse, keyboard) {
        (Ok(mouse), Ok(keyboard)) => (mouse, keyboard),
        (mouse, keyboard) => {
            let error = mouse
                .as_ref()
                .err()
                .or(keyboard.as_ref().err())
                .map(ToString::to_string)
                .unwrap_or_default();
            unhook(mouse.ok());
            unhook(keyboard.ok());
            let _ = ready.send(Err(format!(
                "Could not install the Windows input hooks: {error}"
            )));
            return;
        }
    };
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    drop(ready);
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {}
    unhook(Some(mouse));
    unhook(Some(keyboard));
}

fn unhook(hook: Option<HHOOK>) {
    if let Some(hook) = hook {
        let _ = unsafe { UnhookWindowsHookEx(hook) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Accessibility::UIA_PaneControlTypeId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_F5, VK_F12};

    fn ctrl(vk: u32) -> Option<Key> {
        combo(vk, true, false, false, false)
    }

    fn letter(c: char) -> u32 {
        u32::from(c)
    }

    fn named(text: &str) -> Option<Key> {
        Some(Key::Combo(text.into()))
    }

    #[test]
    fn enter_and_tab_need_no_modifier() {
        assert_eq!(
            combo(u32::from(VK_RETURN.0), false, false, false, false),
            Some(Key::Enter)
        );
        assert_eq!(
            combo(u32::from(VK_TAB.0), false, false, false, false),
            Some(Key::Tab)
        );
    }

    #[test]
    fn ctrl_combos_are_labelled() {
        assert_eq!(ctrl(letter('S')), named("Ctrl+S"));
        assert_eq!(
            combo(letter('S'), true, false, true, false),
            named("Ctrl+Shift+S")
        );
        assert_eq!(
            combo(u32::from(VK_F5.0), true, true, false, false),
            named("Ctrl+Alt+F5")
        );
        assert_eq!(ctrl(letter('1')), named("Ctrl+1"));
    }

    #[test]
    fn plain_keys_are_ignored() {
        assert_eq!(combo(letter('S'), false, false, false, false), None);
        assert_eq!(combo(letter('S'), false, true, true, false), None);
    }

    #[test]
    fn clipboard_and_undo_shortcuts_are_skipped() {
        for c in ['C', 'V', 'X', 'A', 'Z', 'Y'] {
            assert_eq!(ctrl(letter(c)), None, "Ctrl+{c}");
        }
        assert_eq!(
            combo(letter('C'), true, true, false, false),
            named("Ctrl+Alt+C")
        );
    }

    #[test]
    fn altgr_is_ignored() {
        assert_eq!(combo(letter('S'), true, true, false, true), None);
        assert_eq!(combo(letter('Q'), true, false, false, true), None);
    }

    #[test]
    fn key_labels() {
        assert_eq!(key_label(letter('0')).as_deref(), Some("0"));
        assert_eq!(key_label(letter('9')).as_deref(), Some("9"));
        assert_eq!(key_label(letter('A')).as_deref(), Some("A"));
        assert_eq!(key_label(letter('Z')).as_deref(), Some("Z"));
        assert_eq!(key_label(u32::from(VK_F1.0)).as_deref(), Some("F1"));
        assert_eq!(key_label(u32::from(VK_F12.0)).as_deref(), Some("F12"));
        assert_eq!(key_label(u32::from(VK_F24.0)).as_deref(), Some("F24"));
        assert_eq!(key_label(u32::from(VK_ESCAPE.0)), None);
        assert_eq!(key_label(u32::from(VK_RETURN.0)), None);
        assert_eq!(key_label(0xBA), None);
    }

    #[test]
    fn roles_follow_control_types() {
        assert_eq!(role_for(UIA_ButtonControlTypeId, false), Role::Button);
        assert_eq!(role_for(UIA_SplitButtonControlTypeId, false), Role::Button);
        assert_eq!(role_for(UIA_HyperlinkControlTypeId, false), Role::Link);
        assert_eq!(role_for(UIA_CheckBoxControlTypeId, false), Role::CheckBox);
        assert_eq!(role_for(UIA_RadioButtonControlTypeId, false), Role::Radio);
        assert_eq!(role_for(UIA_TabItemControlTypeId, false), Role::Tab);
        assert_eq!(role_for(UIA_MenuItemControlTypeId, false), Role::MenuItem);
        assert_eq!(role_for(UIA_ListItemControlTypeId, false), Role::ListItem);
        assert_eq!(role_for(UIA_TreeItemControlTypeId, false), Role::ListItem);
        assert_eq!(role_for(UIA_DataItemControlTypeId, false), Role::ListItem);
        assert_eq!(role_for(UIA_ComboBoxControlTypeId, false), Role::ComboBox);
        assert_eq!(role_for(UIA_EditControlTypeId, false), Role::TextField);
        assert_eq!(role_for(UIA_PaneControlTypeId, false), Role::Other);
    }

    #[test]
    fn only_editable_documents_are_text() {
        assert_eq!(role_for(UIA_DocumentControlTypeId, true), Role::TextArea);
        assert_eq!(role_for(UIA_DocumentControlTypeId, false), Role::Other);
    }

    #[test]
    fn long_text_is_capped() {
        assert_eq!(capped("short".into()), "short");
        assert_eq!(capped("é".repeat(MAX_TEXT + 10)).chars().count(), MAX_TEXT);
    }

    #[test]
    fn shouting_stems_are_softened() {
        assert_eq!(friendly_stem("EXCEL".into()), "Excel");
        assert_eq!(friendly_stem("WINWORD".into()), "Winword");
        assert_eq!(friendly_stem("chrome".into()), "chrome");
        assert_eq!(friendly_stem("Code".into()), "Code");
        assert_eq!(friendly_stem("7Z".into()), "7z");
        assert_eq!(friendly_stem("123".into()), "123");
    }
}
