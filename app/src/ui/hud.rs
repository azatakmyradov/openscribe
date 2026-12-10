use openscribe_core::describe;
use rune::{
    Beat, Color, Cursor, Cx, Easing, El, Icon, Sequence, Span, Tx, col, el, icon, rich, row, text,
};

use crate::shell::{HUD_SIZE, Island};
use crate::state::App;
use crate::theme;

static BREATHE: [Beat; 3] = [
    Beat::new(0.0).opacity(1.0),
    Beat::new(0.8).opacity(0.3).easing(Easing::EASE_IN_OUT),
    Beat::new(1.6).opacity(1.0).easing(Easing::EASE_IN_OUT),
];
static ARRIVE: [Beat; 2] = [
    Beat::new(0.0).opacity(0.0).translate(0.0, 6.0),
    Beat::new(0.28)
        .opacity(1.0)
        .translate(0.0, 0.0)
        .easing(Easing::EASE_OUT),
];

const MARGIN: f32 = 10.0;

fn white(a: f32) -> Color {
    Color::WHITE.alpha(a)
}

fn round_button(
    key: &str,
    i: &'static Icon,
    label: &str,
    fill: Color,
    hover: Color,
    f: fn(&mut App, &mut Tx),
) -> El {
    row()
        .key(key.to_string())
        .size(36.0, 36.0)
        .radius(18.0)
        .center()
        .fill(fill)
        .hover(hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.to_string())
        .focusable(true)
        .on_press(f)
        .child(icon(i, 16.0).color(Color::WHITE))
}

fn last_step(k: &rune_kit::Kit, s: &App, steps: usize, paused: bool) -> El {
    let Some(t) = s.session.as_ref().and_then(|x| x.last_step.as_deref()) else {
        let hint = if paused {
            "Clicks are ignored while paused"
        } else {
            "Each click becomes a step"
        };
        return text(hint).font(k.ty.ui).color(white(0.62)).truncate();
    };
    let mut content = String::new();
    let mut spans = Vec::new();
    for (piece, bold) in describe::spans(t) {
        let start = content.len();
        content.push_str(piece);
        if bold {
            spans.push(
                Span::new(start, content.len())
                    .weight(650.0)
                    .color(Color::WHITE),
            );
        }
    }
    rich(content, spans)
        .font(k.ty.ui)
        .color(white(0.82))
        .truncate()
        .key(format!("last-{steps}"))
        .sequence(Sequence::new(&ARRIVE))
}

pub fn view(s: &App, _: &mut Cx<App>) -> El {
    if cfg!(target_os = "macos") {
        return island(s, crate::shell::island(), s.island_open);
    }
    let k = theme::kit(true);
    let Some((guide, paused)) = s.recording() else {
        return el().w_full().h_full();
    };
    let steps = s.lib.guide(guide).map_or(0, |g| g.action_count());
    let clock = crate::shell::clock(s).unwrap_or_else(|| "00:00".into());

    let tint = if paused {
        k.c.warning.icon
    } else {
        theme::recording()
    };
    let mut dot = el()
        .key(if paused { "dot-paused" } else { "dot-live" })
        .size(10.0, 10.0)
        .radius(5.0)
        .fill(tint);
    if !paused {
        dot = dot.sequence(Sequence::new(&BREATHE).repeating());
    }
    let status = row()
        .gap(8.0)
        .center_y()
        .px(12.0)
        .h(36.0)
        .radius(18.0)
        .fill(tint.alpha(0.16))
        .child(dot)
        .child(
            text(if paused { "PAUSED" } else { "REC" })
                .font(rune::TextStyle {
                    size: 11.0,
                    weight: 700.0,
                    tracking: 0.8,
                    ..k.ty.small_medium
                })
                .color(tint),
        )
        .child(
            text(clock)
                .font(rune::TextStyle {
                    size: 14.0,
                    weight: 600.0,
                    ..k.ty.mono
                })
                .color(Color::WHITE),
        );

    let info = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(1.0)
        .child(
            text(crate::ui::common::plural(
                steps,
                "step captured",
                "steps captured",
            ))
            .font(k.ty.small)
            .color(white(0.55)),
        )
        .child(last_step(&k, s, steps, paused));

    let pause = round_button(
        "hud-pause",
        if paused { &theme::PLAY } else { &theme::PAUSE },
        if paused {
            "Resume recording"
        } else {
            "Pause recording"
        },
        white(0.09),
        white(0.18),
        |s, _| s.toggle_pause(),
    );
    let stop = row()
        .key("hud-stop")
        .h(36.0)
        .px(14.0)
        .gap(7.0)
        .radius(18.0)
        .center_y()
        .fill(theme::recording())
        .hover(theme::recording().mix(Color::WHITE, 0.15))
        .cursor(Cursor::Pointer)
        .role("button")
        .label("Finish recording")
        .focusable(true)
        .on_press(|s: &mut App, tx: &mut Tx| s.stop_recording(tx))
        .child(icon(&theme::STOP, 14.0).color(Color::WHITE))
        .child(text("Finish").font(k.ty.ui_medium).color(Color::WHITE));

    let pill = row()
        .key("hud-pill")
        .w(HUD_SIZE.0 - MARGIN * 2.0)
        .h(HUD_SIZE.1 - MARGIN * 2.0)
        .radius((HUD_SIZE.1 - MARGIN * 2.0) / 2.0)
        .fill(
            rune::color::hex("#141417")
                .unwrap_or(Color::BLACK)
                .alpha(0.96),
        )
        .border(1.0, white(0.10))
        .shadow(4.0, 14.0, Color::BLACK.alpha(0.35))
        .pl(10.0)
        .pr(10.0)
        .gap(12.0)
        .center_y()
        .window_drag()
        .role("toolbar")
        .label("OpenScribe recording")
        .child(status)
        .child(info)
        .child(pause)
        .child(stop);
    row().w_full().h_full().center().child(pill)
}

fn dot(paused: bool, tint: Color) -> El {
    let dot = el()
        .key(if paused { "dot-paused" } else { "dot-live" })
        .size(8.0, 8.0)
        .radius(4.0)
        .fill(tint);
    if paused {
        dot
    } else {
        dot.sequence(Sequence::new(&BREATHE).repeating())
    }
}

pub fn island(s: &App, geo: Island, open: bool) -> El {
    let k = theme::kit(true);
    let Some((guide, paused)) = s.recording() else {
        return el().w_full().h_full();
    };
    let steps = s.lib.guide(guide).map_or(0, |g| g.action_count());
    let tint = if paused {
        k.c.warning.icon
    } else {
        theme::recording()
    };
    let clock = text(crate::shell::clock(s).unwrap_or_else(|| "00:00".into()))
        .key("island-clock")
        .font(rune::TextStyle {
            size: 13.0,
            weight: 600.0,
            ..k.ty.mono
        })
        .color(if paused { white(0.6) } else { Color::WHITE });
    let (w, _) = geo.size(open);
    let top = if let Some(notch) = geo.notch {
        let wing = (w - notch) / 2.0;
        row()
            .key("island-top")
            .w_full()
            .h(geo.bar)
            .child(
                row()
                    .w(wing)
                    .h_full()
                    .center_y()
                    .justify_end()
                    .pr(Island::WING / 2.0 - 4.0)
                    .child(dot(paused, tint)),
            )
            .child(el().w(notch).a11y_hidden())
            .child(row().w(wing).h_full().center_y().pl(12.0).child(clock))
    } else {
        row()
            .key("island-top")
            .w_full()
            .h(geo.bar)
            .center()
            .gap(8.0)
            .child(dot(paused, tint))
            .child(clock)
    };
    let mut island = col()
        .key("island")
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .corners([
            0.0,
            0.0,
            if open { 22.0 } else { 12.0 },
            if open { 22.0 } else { 12.0 },
        ])
        .clip_rounded(if open { 22.0 } else { 12.0 })
        .role("toolbar")
        .label(if paused {
            "OpenScribe recording, paused"
        } else {
            "OpenScribe recording"
        })
        .hover_delays(
            std::time::Duration::from_millis(60),
            std::time::Duration::from_millis(350),
        )
        .on_hover_change(|s: &mut App, inside: bool, _: &mut Tx| s.island_open = inside)
        .child(top);
    if open {
        let info = col()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .gap(1.0)
            .child(
                text(crate::ui::common::plural(steps, "step", "steps"))
                    .font(k.ty.small)
                    .color(white(0.5)),
            )
            .child(last_step(&k, s, steps, paused));
        let pause = round_button(
            "island-pause",
            if paused { &theme::PLAY } else { &theme::PAUSE },
            if paused {
                "Resume recording"
            } else {
                "Pause recording"
            },
            white(0.12),
            white(0.22),
            |s, _| s.toggle_pause(),
        );
        let stop = row()
            .key("island-stop")
            .h(36.0)
            .px(14.0)
            .gap(6.0)
            .radius(18.0)
            .center_y()
            .fill(theme::recording())
            .hover(theme::recording().mix(Color::WHITE, 0.15))
            .cursor(Cursor::Pointer)
            .role("button")
            .label("Finish recording")
            .focusable(true)
            .on_press(|s: &mut App, tx: &mut Tx| s.stop_recording(tx))
            .child(icon(&theme::STOP, 12.0).color(Color::WHITE))
            .child(text("Finish").font(k.ty.ui_medium).color(Color::WHITE));
        island = island.child(
            row()
                .key("island-controls")
                .w_full()
                .grow(1.0)
                .pl(18.0)
                .pr(11.0)
                .pb(4.0)
                .gap(8.0)
                .center_y()
                .child(info)
                .child(pause)
                .child(stop),
        );
    }
    island
}
