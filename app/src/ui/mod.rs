//! The window: a sidebar, the screen on show, and the overlays above them.

mod common;
mod edit;
mod feedback;
mod guide;
mod guides;
mod home;
mod modals;
mod settings;
mod sidebar;
mod sop;
mod sops;

use rune::{Cx, El, Spring, col};
use rune_kit::shell::{PaneMotion, SidebarToggle, SplitView, Toolbar};
use rune_kit::ControlSize;

pub use common::Ui;

use crate::state::{App, Screen};
use crate::theme;

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dark = s.dark(cx.system_dark());
    let k = theme::kit(dark);
    let ui = Ui { s, k: &k, dark };
    let mut layer = Vec::new();
    let main = match &s.screen {
        Screen::Home => home::view(&ui, &mut layer),
        Screen::Guides => guides::view(&ui, &mut layer),
        Screen::Guide(id) => guide::view(&ui, id, &mut layer),
        Screen::Sops => sops::view(&ui, &mut layer),
        Screen::Sop(id) => sop::view(&ui, id, &mut layer),
        Screen::Feedback => feedback::view(&ui, &mut layer),
        Screen::Settings => settings::view(&ui, &mut layer),
    };
    let main = col().key(format!("screen-{}", s.screen.name())).w_full().h_full().min_h(0.0).fill(k.c.bg_base).child(main);
    modals::view(&ui, &mut layer);
    if let Some(n) = common::notice(&ui) {
        layer.push(n);
    }
    let toolbar = Toolbar::new().title(toolbar_title(s)).trailing(common::toolbar_actions(&ui));
    let body = SplitView::new(main)
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, sidebar::view(&ui))
        .toolbar(toolbar)
        .titlebar_inset(cx.titlebar_inset())
        .frame_inset(8.0)
        .toolbar_in_panel()
        .sidebar_padding(14.0, 10.0)
        .sidebar_toggle(SidebarToggle::new().size(ControlSize::Large).past_lights(16.0).edge(18.0).gap(4.0).in_header())
        .pane_motion(PaneMotion::new().spring(Spring::new(0.3, 0.0)))
        .reduced_motion(cx.is_reduced_motion())
        .build(&k);
    rune_kit::root(body, layer)
}

fn toolbar_title(s: &App) -> String {
    match &s.screen {
        Screen::Guide(id) => s.lib.guide(id).map_or("Guide".into(), |g| g.title.clone()),
        Screen::Sop(id) => s.lib.sop(id).map_or("SOP".into(), |x| x.title.clone()),
        other => other.name().into(),
    }
}
