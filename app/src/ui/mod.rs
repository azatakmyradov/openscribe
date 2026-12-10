pub mod common;
mod edit;
mod feedback;
mod guide;
mod guides;
pub mod hud;
mod modals;
mod settings;
mod sidebar;
mod sop;
mod sops;

use rune::{Cx, El, Spring, col, el, row};
use rune_kit::ControlSize;
use rune_kit::shell::{PaneMotion, SidebarToggle, SplitView, Toolbar};

pub use common::Ui;

use crate::state::{App, Screen};
use crate::theme;

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dark = s.dark(cx.system_dark());
    let k = theme::kit(dark);
    let ui = Ui { s, k: &k, dark };
    let mut layer = Vec::new();
    let page = match &s.screen {
        Screen::Guides => guides::view(&ui, &mut layer),
        Screen::Guide(id) => guide::view(&ui, id, &mut layer),
        Screen::Sops => sops::view(&ui, &mut layer),
        Screen::Sop(id) => sop::view(&ui, id, &mut layer),
        Screen::Feedback => feedback::view(&ui, &mut layer),
        Screen::Settings => settings::view(&ui, &mut layer),
    };
    // On macOS the header rides in the toolbar band beside the traffic lights.
    let mac = cfg!(target_os = "macos");
    let mut toolbar = Toolbar::new();
    let main = if mac {
        let mut lead = page.lead(&ui);
        if !page.back && s.sidebar.is_open() {
            // The band pads 12 beside an open sidebar; the title still lands on the text rail.
            lead.insert(
                0,
                el().key("pane-rail").w(common::RAIL - 16.0).a11y_hidden(),
            );
        }
        for e in lead {
            toolbar = toolbar.leading(e);
        }
        toolbar = toolbar.trailing(
            row()
                .key("pane-actions")
                .gap(8.0)
                .center_y()
                .children(page.actions),
        );
        page.body
    } else {
        page.with_header(&ui)
    };
    let main = col()
        .key(format!("screen-{}", s.screen.name()))
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(main);
    modals::view(&ui, &mut layer);
    if let Some(n) = common::notice(&ui) {
        layer.push(n);
    }
    let insets = cx.chrome_insets();
    let own_titlebar = cfg!(windows) && insets.height > 0.0;
    if own_titlebar {
        toolbar = toolbar.trailing(
            row().child(
                el().key("caption-clear")
                    .w((insets.trailing - 4.0).max(0.0))
                    .a11y_hidden(),
            ),
        );
    }
    let mut split = SplitView::new(main)
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, sidebar::view(&ui))
        .toolbar(toolbar)
        .titlebar_inset(cx.titlebar_inset())
        .frame_inset(8.0)
        .sidebar_padding(10.0, 10.0)
        .sidebar_toggle(
            SidebarToggle::new()
                .size(ControlSize::Large)
                .past_lights(16.0)
                .edge(14.0)
                .gap(4.0)
                .in_header(),
        )
        .pane_motion(PaneMotion::new().spring(Spring::new(0.3, 0.0)))
        .reduced_motion(cx.is_reduced_motion());
    if !own_titlebar {
        split = split.toolbar_in_panel();
    }
    rune_kit::root(split.build(&k), layer)
}
