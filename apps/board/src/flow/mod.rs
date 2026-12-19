//! A node-graph canvas in the style of xyflow: pan, zoom, draggable nodes, edges that float
//! between them, a minimap and zoom controls. This module knows nothing about agents. `swarm`
//! hands it node cards and edges, and it draws and moves them.
//!
//! World points have their origin at the middle of the canvas. A node's position is its centre.

mod controls;
mod edges;
mod layout;
mod minimap;
mod view;
mod viewport;

use std::collections::HashMap;
use std::f32::consts::TAU;

use rune::Live;

pub use view::{Card, Link, canvas};
pub use viewport::Camera;
use viewport::Rect;

use crate::model::Agent;

/// A node's box in world points: a circle with its name and state under it.
pub const NODE_W: f32 = 156.0;
pub const NODE_H: f32 = 104.0;
/// A circle's radius, and the larger radius of the root.
pub const CIRCLE_R: f32 = 30.0;
pub const ROOT_R: f32 = 38.0;
/// How far the circle's centre sits above the box centre.
pub const CIRCLE_LIFT: f32 = 16.0;
/// Room kept between cards when the layout pushes overlapping ones apart: sideways, then up
/// and down. Sideways needs more, so an edge between neighbours has room to show.
const GAP_X: f32 = 44.0;
const GAP_Y: f32 = 28.0;
/// How far from its parent a new node first appears.
const SPAWN_DISTANCE: f32 = 250.0;

/// A node being dragged: its id and where it was when the press began.
#[derive(Clone, Debug)]
pub struct Grab {
    pub id: String,
    pub from: [f32; 2],
}

/// Everything the flow canvas keeps between frames.
pub struct Flow {
    /// The camera, as the view reads it. `offset` and `zoom` hold the same numbers for the GPU:
    /// the world layer binds them, so a pan or zoom needs no new layout.
    pub camera: Camera,
    offset: Live<[f32; 2]>,
    zoom: Live<f32>,
    /// Each node's centre in world points. A node you move stays where you put it.
    pub nodes: HashMap<String, [f32; 2]>,
    /// The node being dragged, if any.
    pub grab: Option<Grab>,
    /// The camera at the start of a pan.
    pub pan_from: Option<Camera>,
    /// The camera has been fitted to the nodes once for this run.
    pub fitted: bool,
}

impl Default for Flow {
    fn default() -> Self {
        Flow {
            camera: Camera::HOME,
            offset: Live::new([0.0, 0.0]),
            zoom: Live::new(1.0),
            nodes: HashMap::new(),
            grab: None,
            pan_from: None,
            fitted: false,
        }
    }
}

impl Flow {
    /// The live cells the world layer binds to.
    pub fn bindings(&self) -> (Live<[f32; 2]>, Live<f32>) {
        (self.offset.clone(), self.zoom.clone())
    }

    /// Moves the camera. The live cells follow at once.
    pub fn set_camera(&mut self, camera: Camera) {
        self.camera = camera;
        self.offset.snap([camera.x, camera.y]);
        self.zoom.snap(camera.zoom);
    }

    /// Where a node's circle is centred, from its box centre.
    pub fn circle_centre(at: [f32; 2]) -> [f32; 2] {
        [at[0], at[1] - CIRCLE_LIFT]
    }

    /// Every node's rectangle.
    pub fn rects(&self) -> Vec<Rect> {
        self.nodes
            .values()
            .map(|c| Rect {
                x: c[0],
                y: c[1],
                w: NODE_W,
                h: NODE_H,
            })
            .collect()
    }

    /// Shows every node in a viewport `size`.
    pub fn fit(&mut self, size: [f32; 2]) {
        self.fitted = true;
        let camera = viewport::fit(&self.rects(), size, 48.0);
        self.set_camera(camera);
    }

    /// Zooms by `factor` about the middle of a viewport `size`.
    pub fn zoom_by(&mut self, factor: f32, size: [f32; 2]) {
        let camera = self
            .camera
            .zoom_about(factor, [size[0] / 2.0, size[1] / 2.0]);
        self.set_camera(camera);
    }

    /// Forgets every node, for a new run.
    pub fn reset(&mut self) {
        self.nodes.clear();
        self.grab = None;
        self.pan_from = None;
        self.fitted = false;
    }

    /// Gives every agent without a position one. The first agents of a run share a force
    /// layout. An agent that spawns later appears near its parent. Agents you already placed
    /// or moved stay where they are. `canvas` is the viewport size, or zeros when not known yet.
    pub fn place(&mut self, agents: &[Agent], canvas: [f32; 2]) {
        self.nodes
            .retain(|id, _| agents.iter().any(|a| &a.id == id));
        if agents.is_empty() {
            return;
        }
        let first = self.nodes.is_empty();
        if first {
            let (width, height) = (900.0, 900.0);
            for p in layout::layout(agents, width, height) {
                self.nodes
                    .insert(p.id, [p.x - width / 2.0, p.y - height / 2.0]);
            }
        } else {
            for agent in agents {
                if self.nodes.contains_key(&agent.id) {
                    continue;
                }
                let anchor = agent
                    .parent
                    .as_ref()
                    .and_then(|p| self.nodes.get(p))
                    .copied()
                    .unwrap_or([0.0, 0.0]);
                let spot = self.free_spot(anchor, &agent.id);
                self.nodes.insert(agent.id.clone(), spot);
            }
        }
        self.separate();
        if first {
            self.fitted = false;
            if canvas[0] > 1.0 && canvas[1] > 1.0 {
                self.fit(canvas);
            }
        }
    }

    /// A spot around `anchor` where no card sits, tried at angles that start from the id.
    fn free_spot(&self, anchor: [f32; 2], id: &str) -> [f32; 2] {
        let start = layout::jitter(id, 7) * TAU;
        let mut best = anchor;
        for turn in 0..16 {
            let angle = start + turn as f32 * TAU / 16.0;
            let spot = [
                anchor[0] + angle.cos() * SPAWN_DISTANCE,
                anchor[1] + angle.sin() * SPAWN_DISTANCE,
            ];
            best = spot;
            let clear = self.nodes.values().all(|c| {
                (c[0] - spot[0]).abs() > NODE_W + GAP_X || (c[1] - spot[1]).abs() > NODE_H + GAP_Y
            });
            if clear {
                break;
            }
        }
        best
    }

    /// Pushes overlapping cards apart along the axis where they overlap least.
    fn separate(&mut self) {
        let mut ids: Vec<String> = self.nodes.keys().cloned().collect();
        ids.sort();
        for _ in 0..80 {
            let mut moved = false;
            for i in 0..ids.len() {
                for j in (i + 1)..ids.len() {
                    let (a, b) = (self.nodes[&ids[i]], self.nodes[&ids[j]]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let overlap_x = NODE_W + GAP_X - dx.abs();
                    let overlap_y = NODE_H + GAP_Y - dy.abs();
                    if overlap_x <= 0.0 || overlap_y <= 0.0 {
                        continue;
                    }
                    moved = true;
                    let (push_x, push_y) = if overlap_x < overlap_y {
                        (overlap_x / 2.0 * if dx >= 0.0 { 1.0 } else { -1.0 }, 0.0)
                    } else {
                        (0.0, overlap_y / 2.0 * if dy >= 0.0 { 1.0 } else { -1.0 })
                    };
                    if let Some(c) = self.nodes.get_mut(&ids[i]) {
                        *c = [a[0] - push_x, a[1] - push_y];
                    }
                    if let Some(c) = self.nodes.get_mut(&ids[j]) {
                        *c = [b[0] + push_x, b[1] + push_y];
                    }
                }
            }
            if !moved {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, parent: Option<&str>) -> Agent {
        Agent {
            id: id.to_owned(),
            parent: parent.map(str::to_owned),
            state: "idle".to_owned(),
            spec: id.to_owned(),
            name: id.to_owned(),
        }
    }

    fn overlaps(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < NODE_W && (a[1] - b[1]).abs() < NODE_H
    }

    #[test]
    fn placed_cards_never_overlap() {
        let mut flow = Flow::default();
        let agents = vec![
            agent("lead", None),
            agent("a", Some("lead")),
            agent("b", Some("lead")),
            agent("c", Some("lead")),
            agent("d", Some("a")),
        ];
        flow.place(&agents, [0.0, 0.0]);
        let spots: Vec<[f32; 2]> = flow.nodes.values().copied().collect();
        for (i, a) in spots.iter().enumerate() {
            for b in &spots[i + 1..] {
                assert!(!overlaps(*a, *b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_moved_node_stays_when_a_new_agent_spawns() {
        let mut flow = Flow::default();
        let mut agents = vec![agent("lead", None), agent("a", Some("lead"))];
        flow.place(&agents, [900.0, 600.0]);
        flow.nodes.insert("a".to_owned(), [-333.0, 222.0]);
        agents.push(agent("b", Some("lead")));
        flow.place(&agents, [900.0, 600.0]);
        assert_eq!(flow.nodes["a"], [-333.0, 222.0]);
        assert!(flow.nodes.contains_key("b"));
    }

    #[test]
    fn nodes_of_agents_that_left_are_dropped() {
        let mut flow = Flow::default();
        flow.place(&[agent("x", None), agent("y", Some("x"))], [0.0, 0.0]);
        flow.place(&[agent("x", None)], [0.0, 0.0]);
        assert_eq!(flow.nodes.len(), 1);
    }

    #[test]
    fn the_first_placement_fits_the_camera_when_the_size_is_known() {
        let mut flow = Flow::default();
        flow.place(&[agent("x", None), agent("y", Some("x"))], [900.0, 600.0]);
        assert!(flow.fitted);
    }
}
