use std::sync::mpsc::Sender;

use crate::{Bounds, Element, Permission, Raw, Shot};

pub fn granted(_: Permission) -> bool {
    false
}

pub fn request(_: Permission) {}

pub fn open_settings(_: Permission) {}

pub struct Backend;

impl Backend {
    pub fn new() -> Result<Backend, String> {
        Err("Desktop capture works on macOS and Windows.".into())
    }
}

impl crate::Backend for Backend {
    type Handle = ();
    fn element_at(&self, _: f64, _: f64) -> Option<(Element, ())> {
        None
    }
    fn focused(&self) -> Option<(Element, ())> {
        None
    }
    fn read(&self, _: &()) -> Option<Element> {
        None
    }
    fn app_name(&self, _: u32) -> String {
        String::new()
    }
    fn capture(&self, _: f64, _: f64, _: Option<Bounds>) -> Option<Shot> {
        None
    }
}

pub struct Hook;

impl Hook {
    pub fn start(_: Sender<Raw>) -> Result<Hook, String> {
        Err("Desktop capture works on macOS and Windows.".into())
    }
}
