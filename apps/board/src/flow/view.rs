//! Draws the flow canvas: dotted paper, edges and node cards inside a world layer that the
//! camera pans and zooms, with the minimap and the controls over it.

use rune::{Color, Drag, El, LineCap, MagnifyEvent, Phase, Shape, Tx, WheelEvent, canvas_with, el};

use super::edges::Route;
use super::{Flow, Grab, NODE_H, NODE_W, controls, minimap};
use crate::design;
use crate::model::State;

/// The world layer's size. Nodes may not leave it.
const WORLD_W: f32 = 2800.0;
const WORLD_H: f32 = 2000.0;
/// Space between paper dots.
const DOT_GAP: f32 = 36.0;
/// A press that moves less than this many points is a click, not a drag.
const CLICK_SLOP: f32 = 4.0;
/// Space between an edge's end and the node it meets.
const EDGE_GAP: f32 = 5.0;

/// One node card for the canvas.
pub struct Card {
    pub id: String,
    pub body: El,
    /// The colour the minimap draws this node in.
    pub tint: Color,
}

/// One edge between two cards.
pub struct Link {
    pub from: String,
    pub to: String,
    pub color: Color,
    /// The edge touches the selected node.
    pub chosen: bool,
    /// The radii of the circles at each end.
    pub from_radius: f32,
    pub to_radius: f32,
}

/// The world's middle, in the world layer's own points.
fn origin() -> [f32; 2] {
    [WORLD_W / 2.0, WORLD_H / 2.0]
}

fn paper() -> Shape {
    let [ox, oy] = origin();
    let mut shape = Shape::new();
    let mut y = oy % DOT_GAP;
    while y < WORLD_H {
        let mut x = ox % DOT_GAP;
        while x < WORLD_W {
            shape = shape.rounded_rect([x - 1.0, y - 1.0, 2.0, 2.0], 1.0, design::paper_dot());
            x += DOT_GAP;
        }
        y += DOT_GAP;
    }
    shape
}

fn edges_shape(s: &State, links: &[Link]) -> Shape {
    let [ox, oy] = origin();
    let centre = |id: &str| {
        let at = Flow::circle_centre(*s.flow.nodes.get(id)?);
        Some([at[0] + ox, at[1] + oy])
    };
    let mut shape = Shape::new();
    for link in links {
        let (Some(from), Some(to)) = (centre(&link.from), centre(&link.to)) else {
            continue;
        };
        let route = Route::between(from, to, link.from_radius, link.to_radius, EDGE_GAP);
        let (band, line, color) = if link.chosen {
            (10.0, 2.6, design::primary().alpha(0.85))
        } else {
            (7.0, 1.8, link.color.alpha(0.6))
        };
        let path = route.path();
        shape = shape
            .stroke_path(&path, band, LineCap::Round, link.color.alpha(0.1))
            .stroke_path(&path, line, LineCap::Round, color)
            .stroke_path(&route.arrow(10.0), 2.2, LineCap::Round, color);
    }
    shape
}

/// A card made draggable: a press that barely moves selects it, a drag moves it.
fn draggable(s: &State, card: Card) -> Option<El> {
    let at = *s.flow.nodes.get(&card.id)?;
    let [ox, oy] = origin();
    let id = card.id;
    Some(
        el().key(format!("node/{id}"))
            .absolute(ox + at[0] - NODE_W / 2.0, oy + at[1] - NODE_H / 2.0)
            .size(NODE_W, NODE_H)
            .on_drag(
                move |s: &mut State, d: &mut Drag, _: &mut Tx| match d.phase {
                    Phase::Down => {
                        if let Some(from) = s.flow.nodes.get(&id) {
                            s.flow.grab = Some(Grab {
                                id: id.clone(),
                                from: *from,
                            });
                        }
                    }
                    Phase::Move => {
                        let zoom = s.flow.camera.zoom;
                        let Some(grab) = s.flow.grab.clone().filter(|g| g.id == id) else {
                            return;
                        };
                        let limit = [WORLD_W / 2.0 - NODE_W, WORLD_H / 2.0 - NODE_H];
                        let moved = [
                            (grab.from[0] + d.dx / zoom).clamp(-limit[0], limit[0]),
                            (grab.from[1] + d.dy / zoom).clamp(-limit[1], limit[1]),
                        ];
                        s.flow.nodes.insert(id.clone(), moved);
                    }
                    Phase::Up => {
                        let grab = s.flow.grab.take().filter(|g| g.id == id);
                        if d.cancelled() {
                            if let Some(grab) = grab {
                                s.flow.nodes.insert(id.clone(), grab.from);
                            }
                        } else if d.dx.abs() + d.dy.abs() < CLICK_SLOP {
                            s.open_node(id.clone());
                        }
                    }
                },
            )
            .child(card.body),
    )
}

/// The canvas: pan with a drag on empty space, zoom with the wheel or a pinch, move a node by
/// dragging it.
pub fn canvas(s: &State, cards: Vec<Card>, links: &[Link]) -> El {
    let (offset, zoom) = s.flow.bindings();
    let tints: Vec<(String, Color)> = cards.iter().map(|c| (c.id.clone(), c.tint)).collect();
    let [ox, oy] = origin();

    let mut world = el()
        .key("world")
        .absolute(-ox, -oy)
        .size(WORLD_W, WORLD_H)
        .origin(0.5, 0.5)
        .live_offset(&offset)
        .live_scale(&zoom)
        .child(
            canvas_with(|_, _| paper())
                .key("flow/paper")
                .absolute(0.0, 0.0)
                .size(WORLD_W, WORLD_H),
        );
    let shape = edges_shape(s, links);
    world = world.child(
        canvas_with(move |_, _| shape.clone())
            .key("flow/edges")
            .absolute(0.0, 0.0)
            .size(WORLD_W, WORLD_H),
    );
    for card in cards {
        if let Some(node) = draggable(s, card) {
            world = world.child(node);
        }
    }

    let mut area = el()
        .key("swarm")
        .grow(1.0)
        .shrink()
        .h_full()
        .fill(design::paper())
        .radius(design::R_CARD)
        .border(1.0, design::border())
        .clip_rounded(design::R_CARD)
        .on_layout(|s: &mut State, rect: [f32; 4]| {
            s.canvas = [rect[2], rect[3]];
            if !s.flow.fitted && !s.flow.nodes.is_empty() {
                let size = s.flow_room();
                s.flow.fit(size);
            }
        })
        .on_drag(|s: &mut State, d: &mut Drag, _: &mut Tx| match d.phase {
            Phase::Down => s.flow.pan_from = Some(s.flow.camera),
            Phase::Move => {
                if let Some(from) = s.flow.pan_from {
                    s.flow.set_camera(super::Camera {
                        x: from.x + d.dx,
                        y: from.y + d.dy,
                        zoom: from.zoom,
                    });
                }
            }
            Phase::Up => {
                s.flow.pan_from = None;
                if !d.cancelled() && d.dx.abs() + d.dy.abs() < CLICK_SLOP {
                    s.set_stats_open(false);
                }
            }
        })
        .on_wheel(|s: &mut State, e: WheelEvent, _: &mut Tx| {
            let factor = (1.0 + e.dy * 0.002).clamp(0.8, 1.25);
            let camera = s.flow.camera.zoom_about(factor, [e.x, e.y]);
            s.flow.set_camera(camera);
            true
        })
        .on_magnify(|s: &mut State, e: MagnifyEvent, _: &mut Tx| {
            let camera = s
                .flow
                .camera
                .zoom_about((1.0 + e.delta).max(0.1), [e.x, e.y]);
            s.flow.set_camera(camera);
            true
        })
        .child(world);
    if let Some(map) = minimap::overlay(s, &tints) {
        area = area.child(map);
    }
    area.child(controls::overlay(s))
}
