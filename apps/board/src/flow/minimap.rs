//! The minimap: every node as a small block, and the part of the world that shows as a frame.
//! Drag on it to move the camera.

use rune::{Color, Drag, El, LineCap, Path, Shape, Tx, canvas_with, el};

use super::Flow;
use super::viewport::{self, Camera, Rect};
use crate::design;
use crate::model::State;

pub const WIDTH: f32 = 184.0;
pub const HEIGHT: f32 = 124.0;
/// The canvas must be at least this wide before the minimap shows.
pub const MIN_CANVAS_WIDTH: f32 = 520.0;

/// How the world maps into the minimap's own points.
#[derive(Clone, Copy, Debug)]
struct Map {
    centre: [f32; 2],
    scale: f32,
}

impl Map {
    /// A map that holds every node and the visible frame.
    fn new(rects: &[Rect], camera: &Camera, canvas: [f32; 2]) -> Map {
        let mut all = rects.to_vec();
        all.push(camera.visible(canvas));
        let area = viewport::bounds(&all).unwrap_or(Rect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        });
        let scale = ((WIDTH - 16.0) / area.w.max(1.0)).min((HEIGHT - 16.0) / area.h.max(1.0));
        Map {
            centre: [area.x, area.y],
            scale,
        }
    }

    fn to_local(self, world: [f32; 2]) -> [f32; 2] {
        [
            WIDTH / 2.0 + (world[0] - self.centre[0]) * self.scale,
            HEIGHT / 2.0 + (world[1] - self.centre[1]) * self.scale,
        ]
    }

    fn to_world(self, local: [f32; 2]) -> [f32; 2] {
        [
            self.centre[0] + (local[0] - WIDTH / 2.0) / self.scale,
            self.centre[1] + (local[1] - HEIGHT / 2.0) / self.scale,
        ]
    }
}

/// The minimap, or `None` when the canvas is too small for it. `tints` holds each node's colour.
pub fn overlay(s: &State, tints: &[(String, Color)]) -> Option<El> {
    if !s.settings.minimap || s.canvas[0] < MIN_CANVAS_WIDTH || s.flow.nodes.is_empty() {
        return None;
    }
    let rects = s.flow.rects();
    let camera = s.flow.camera;
    let canvas = s.canvas;
    let map = Map::new(&rects, &camera, canvas);
    let blocks: Vec<(Rect, Color)> = tints
        .iter()
        .filter_map(|(id, color)| {
            let at = s.flow.nodes.get(id)?;
            Some((
                Rect {
                    x: at[0],
                    y: at[1],
                    w: super::NODE_W,
                    h: super::NODE_H,
                },
                *color,
            ))
        })
        .collect();
    let seen = camera.visible(canvas);
    Some(
        el().key("minimap")
            .absolute(canvas[0] - 16.0 - WIDTH, canvas[1] - 16.0 - HEIGHT)
            .size(WIDTH, HEIGHT)
            .radius(design::R_CARD)
            .fill(design::card_bg())
            .border(1.0, design::border())
            .clip_rounded(design::R_CARD)
            .on_drag(move |s: &mut State, d: &mut Drag, _: &mut Tx| {
                let rects = s.flow.rects();
                let map = Map::new(&rects, &s.flow.camera, s.canvas);
                let camera = s.flow.camera.centred_on(map.to_world([d.x, d.y]), s.canvas);
                s.flow.set_camera(camera);
            })
            .child(
                canvas_with(move |_, _| {
                    let mut shape = Shape::new();
                    for (rect, color) in &blocks {
                        let [x, y] = map.to_local(Flow::circle_centre([rect.x, rect.y]));
                        let r = (super::CIRCLE_R * map.scale).max(3.0);
                        shape = shape.rounded_rect(
                            [x - r, y - r, r * 2.0, r * 2.0],
                            r,
                            color.alpha(0.8),
                        );
                    }
                    let [left, top] = map.to_local([seen.left(), seen.top()]);
                    let [right, bottom] = map.to_local([seen.right(), seen.bottom()]);
                    let frame = Path::new()
                        .move_to([left, top])
                        .line_to([right, top])
                        .line_to([right, bottom])
                        .line_to([left, bottom])
                        .close();
                    shape.stroke_path(&frame, 1.5, LineCap::Round, design::primary().alpha(0.8))
                })
                .key("minimap/map")
                .w_full()
                .h_full(),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_and_world_round_trip() {
        let rects = [Rect {
            x: 100.0,
            y: -50.0,
            w: 188.0,
            h: 76.0,
        }];
        let map = Map::new(&rects, &Camera::HOME, [800.0, 600.0]);
        let back = map.to_world(map.to_local([123.0, 45.0]));
        assert!((back[0] - 123.0).abs() < 1e-2 && (back[1] - 45.0).abs() < 1e-2);
    }

    #[test]
    fn everything_fits_inside_the_panel() {
        let rects = [
            Rect {
                x: -900.0,
                y: -500.0,
                w: 188.0,
                h: 76.0,
            },
            Rect {
                x: 900.0,
                y: 500.0,
                w: 188.0,
                h: 76.0,
            },
        ];
        let map = Map::new(&rects, &Camera::HOME, [800.0, 600.0]);
        for r in rects {
            let [x, y] = map.to_local([r.left(), r.top()]);
            assert!(x >= 0.0 && y >= 0.0);
            let [x, y] = map.to_local([r.right(), r.bottom()]);
            assert!(x <= WIDTH && y <= HEIGHT);
        }
    }
}
