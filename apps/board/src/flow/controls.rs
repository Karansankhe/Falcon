//! The zoom controls in the corner of the canvas: zoom out, the zoom level, zoom in and fit.

use rune::{El, el, row, text};

use crate::design;
use crate::model::State;

/// How much one press of a zoom button changes the zoom.
const STEP: f32 = 1.25;

fn button(key: &str, label: &str, width: f32, press: fn(&mut State)) -> El {
    el().key(format!("flow/{key}"))
        .size(width, 30.0)
        .center()
        .radius(design::R_CHROME)
        .hover_fill(design::muted())
        .child(
            text(label.to_owned())
                .font(design::SMALL_MEDIUM)
                .color(design::foreground()),
        )
        .description(label.to_owned())
        .on_press(move |s: &mut State| press(s))
}

/// The control bar, at the bottom left of a canvas of height `canvas_height`.
pub fn overlay(s: &State) -> El {
    row()
        .key("flow/controls")
        .absolute(16.0, s.canvas[1] - 16.0 - 38.0)
        .h(38.0)
        .px(4.0)
        .gap(2.0)
        .center_y()
        .radius(design::R_CARD)
        .fill(design::card_bg())
        .border(1.0, design::border())
        .child(button("out", "−", 30.0, |s| {
            let size = s.flow_room();
            s.flow.zoom_by(1.0 / STEP, size);
        }))
        .child(
            el().key("flow/level").w(44.0).center().child(
                text(format!("{:.0}%", s.flow.camera.zoom * 100.0))
                    .font(design::XS)
                    .color(design::muted_foreground()),
            ),
        )
        .child(button("in", "+", 30.0, |s| {
            let size = s.flow_room();
            s.flow.zoom_by(STEP, size);
        }))
        .child(button("fit", "Fit", 40.0, |s| {
            let size = s.flow_room();
            s.flow.fit(size);
        }))
}
