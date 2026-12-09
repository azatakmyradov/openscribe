//! The in-place editor: whatever text a click opened, edited where it sits. Return (or leaving
//! the field) saves it, Escape puts it back.

use rune::{El, KeyEvent, TextStyle, Tx};
use rune_kit::{TextArea, TextInput};

use super::Ui;
use crate::state::App;

fn esc(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if ev.key == rune::Key::Escape {
        s.cancel_edit();
        return true;
    }
    false
}

/// One line: titles, step text, metadata.
pub fn line(ui: &Ui, key: &str, style: TextStyle, placeholder: &str) -> Option<El> {
    let e = ui.s.editing.as_ref()?;
    Some(
        TextInput::new(&e.edit)
            .plain()
            .text_style(style)
            .height(style.line_height.max(style.size * 1.25) + 10.0)
            .width(None)
            .placeholder(placeholder)
            .on_edit_opt(|s: &mut App| s.editing.as_mut().map(|e| &mut e.edit))
            .on_submit(|s: &mut App, _| s.commit_edit())
            .on_blur(|s: &mut App, _| s.commit_edit())
            .on_key(esc)
            .build(ui.k)
            .key(format!("edit-{key}"))
            .w_full(),
    )
}

/// Several lines: descriptions and SOP sections. Return adds a line; leaving the field saves.
pub fn area(ui: &Ui, key: &str, placeholder: &str) -> Option<El> {
    let e = ui.s.editing.as_ref()?;
    Some(
        TextArea::new(&e.edit)
            .width(None)
            .auto_grow(3, 16)
            .placeholder(placeholder)
            .return_inserts_newline(true)
            .on_edit_opt(|s: &mut App| s.editing.as_mut().map(|e| &mut e.edit))
            .on_blur(|s: &mut App, _| s.commit_edit())
            .on_key(esc)
            .build(ui.k)
            .key(format!("edit-{key}"))
            .w_full(),
    )
}
