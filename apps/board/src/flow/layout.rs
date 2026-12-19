//! Where each agent sits on the swarm canvas. Pure geometry: the flow canvas starts from what this returns.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use crate::model::Agent;

/// One agent's node: its centre and radius in canvas points.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id: String,
    pub parent: Option<String>,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

/// Room kept free around the canvas edge for node labels.
const MARGIN_X: f32 = 80.0;
const MARGIN_TOP: f32 = 80.0;
const MARGIN_BOTTOM: f32 = 90.0;

/// The node radius for a spawn depth: the root is the biggest.
fn radius_for(depth: usize) -> f32 {
    match depth {
        0 => 30.0,
        1 => 21.0,
        _ => 14.0,
    }
}

/// The agents as a forest: each agent's children, and the roots.
struct Forest<'a> {
    children: HashMap<&'a str, Vec<&'a str>>,
    roots: Vec<&'a str>,
}

impl<'a> Forest<'a> {
    fn new(agents: &'a [Agent]) -> Self {
        let known: HashMap<&str, ()> = agents.iter().map(|a| (a.id.as_str(), ())).collect();
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut roots = Vec::new();
        for a in agents {
            match a.parent.as_deref() {
                Some(p) if known.contains_key(p) && p != a.id => {
                    children.entry(p).or_default().push(a.id.as_str());
                }
                _ => roots.push(a.id.as_str()),
            }
        }
        Forest { children, roots }
    }

    fn kids(&self, id: &str) -> &[&'a str] {
        self.children.get(id).map_or(&[], Vec::as_slice)
    }

    /// How many leaves lie under `id`, counting `id` itself when it has none.
    fn leaves(&self, id: &str) -> usize {
        let kids = self.kids(id);
        if kids.is_empty() {
            1
        } else {
            kids.iter().map(|k| self.leaves(k)).sum()
        }
    }
}

/// Places every agent for a canvas `width` by `height` points, like a force graph that has
/// settled: links pull parents and children together and nodes push each other apart.
pub fn layout(agents: &[Agent], width: f32, height: f32) -> Vec<Placed> {
    let forest = Forest::new(agents);
    let mut placed = force(&forest, width, height);
    // Keep the input order, so views and tests do not depend on how the layout walks the forest.
    let order: HashMap<&str, usize> = agents
        .iter()
        .enumerate()
        .map(|(i, a)| (a.id.as_str(), i))
        .collect();
    placed.sort_by_key(|p| order.get(p.id.as_str()).copied().unwrap_or(usize::MAX));
    let parents: HashMap<&str, &str> = agents
        .iter()
        .filter_map(|a| Some((a.id.as_str(), a.parent.as_deref()?)))
        .collect();
    for p in &mut placed {
        p.parent = parents.get(p.id.as_str()).map(|s| (*s).to_owned());
    }
    placed
}

fn make(id: &str, depth: usize, x: f32, y: f32) -> Placed {
    Placed {
        id: id.to_owned(),
        parent: None,
        x,
        y,
        radius: radius_for(depth),
    }
}

/// The room the nodes may use, as `(left, top, right, bottom)`.
fn bounds(width: f32, height: f32) -> (f32, f32, f32, f32) {
    let right = (width - MARGIN_X).max(MARGIN_X + 1.0);
    let bottom = (height - MARGIN_BOTTOM).max(MARGIN_TOP + 1.0);
    (MARGIN_X, MARGIN_TOP, right, bottom)
}

/// Every agent as `(id, depth, angle)` with angles that share the circle by leaf count. A
/// lone root takes the centre; several roots share the circle and sit on the first ring.
fn rings(forest: &Forest<'_>) -> Vec<(String, usize, f32)> {
    fn walk(
        forest: &Forest<'_>,
        id: &str,
        depth: usize,
        from: f32,
        to: f32,
        out: &mut Vec<(String, usize, f32)>,
    ) {
        out.push((id.to_owned(), depth, (from + to) / 2.0));
        let total = forest.leaves(id) as f32;
        let mut at = from;
        for kid in forest.kids(id) {
            let span = (to - from) * forest.leaves(kid) as f32 / total;
            walk(forest, kid, depth + 1, at, at + span, out);
            at += span;
        }
    }
    let mut out = Vec::new();
    match forest.roots.as_slice() {
        [] => {}
        [root] => walk(forest, root, 0, -PI / 2.0, TAU - PI / 2.0, &mut out),
        roots => {
            // Several roots: each gets its own slice of the circle, one ring out.
            let total: f32 = roots.iter().map(|r| forest.leaves(r) as f32).sum();
            let mut at = -PI / 2.0;
            for root in roots {
                let span = TAU * forest.leaves(root) as f32 / total;
                walk(forest, root, 1, at, at + span, &mut out);
                at += span;
            }
        }
    }
    out
}

fn radial(forest: &Forest<'_>, width: f32, height: f32) -> Vec<Placed> {
    let (left, top, right, bottom) = bounds(width, height);
    let (cx, cy) = ((left + right) / 2.0, (top + bottom) / 2.0);
    let reach = ((right - left) / 2.0).min((bottom - top) / 2.0);
    let deepest = rings(forest).iter().map(|r| r.1).max().unwrap_or(0).max(1);
    let step = reach / deepest as f32;
    rings(forest)
        .into_iter()
        .map(|(id, depth, angle)| {
            let r = step * depth as f32;
            make(&id, depth, cx + r * angle.cos(), cy + r * angle.sin())
        })
        .collect()
}

/// A repeatable number in `0.0..1.0` for an id, so the same swarm always settles the same way.
pub(super) fn jitter(id: &str, salt: u32) -> f32 {
    let mut h: u32 = 2_166_136_261 ^ salt;
    for b in id.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(16_777_619);
    }
    (h % 10_000) as f32 / 10_000.0
}

fn force(forest: &Forest<'_>, width: f32, height: f32) -> Vec<Placed> {
    let (left, top, right, bottom) = bounds(width, height);
    // Start from the radial layout, nudged so no two nodes start on one spot.
    let mut nodes = radial(forest, width, height);
    for n in &mut nodes {
        n.x += (jitter(&n.id, 1) - 0.5) * 40.0;
        n.y += (jitter(&n.id, 2) - 0.5) * 40.0;
    }
    let parent_of: HashMap<&str, &str> = forest
        .children
        .iter()
        .flat_map(|(p, ks)| ks.iter().map(move |k| (*k, *p)))
        .collect();
    let index: HashMap<String, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();
    let links: Vec<(usize, usize)> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| Some((*index.get(*parent_of.get(n.id.as_str())?)?, i)))
        .collect();
    let (cx, cy) = ((left + right) / 2.0, (top + bottom) / 2.0);
    let rest = ((right - left).min(bottom - top) / 3.0).clamp(90.0, 270.0);

    for step in 0..220 {
        let cooling = 1.0 - step as f32 / 220.0;
        let mut push = vec![(0.0_f32, 0.0_f32); nodes.len()];
        for i in 0..nodes.len() {
            for j in (i + 1)..nodes.len() {
                let (dx, dy) = (nodes[i].x - nodes[j].x, nodes[i].y - nodes[j].y);
                let d2 = (dx * dx + dy * dy).max(25.0);
                let f = 30_000.0 / d2;
                let d = d2.sqrt();
                push[i].0 += dx / d * f;
                push[i].1 += dy / d * f;
                push[j].0 -= dx / d * f;
                push[j].1 -= dy / d * f;
            }
        }
        for &(a, b) in &links {
            let (dx, dy) = (nodes[b].x - nodes[a].x, nodes[b].y - nodes[a].y);
            let d = (dx * dx + dy * dy).sqrt().max(1.0);
            let f = (d - rest) * 0.06;
            push[a].0 += dx / d * f;
            push[a].1 += dy / d * f;
            push[b].0 -= dx / d * f;
            push[b].1 -= dy / d * f;
        }
        for (n, p) in nodes.iter_mut().zip(&push) {
            // A soft pull to the middle keeps loose groups from drifting off.
            let (gx, gy) = ((cx - n.x) * 0.012, (cy - n.y) * 0.012);
            let limit = 14.0 * cooling + 0.5;
            n.x = (n.x + (p.0 + gx).clamp(-limit, limit)).clamp(left, right);
            n.y = (n.y + (p.1 + gy).clamp(-limit, limit)).clamp(top, bottom);
        }
    }
    nodes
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

    fn swarm() -> Vec<Agent> {
        vec![
            agent("lead", None),
            agent("a", Some("lead")),
            agent("b", Some("lead")),
            agent("c", Some("a")),
            agent("d", Some("a")),
        ]
    }

    #[test]
    fn every_agent_is_placed_inside_the_canvas() {
        let placed = layout(&swarm(), 900.0, 600.0);
        assert_eq!(placed.len(), 5);
        for p in &placed {
            assert!((0.0..=900.0).contains(&p.x), "{p:?}");
            assert!((0.0..=600.0).contains(&p.y), "{p:?}");
        }
    }

    #[test]
    fn layout_is_repeatable_and_keeps_input_order() {
        let a = layout(&swarm(), 900.0, 600.0);
        let b = layout(&swarm(), 900.0, 600.0);
        assert_eq!(a, b);
        let ids: Vec<&str> = a.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["lead", "a", "b", "c", "d"]);
    }

    #[test]
    fn linked_agents_sit_closer_than_strangers() {
        let placed = layout(&swarm(), 900.0, 600.0);
        let at = |id: &str| {
            placed
                .iter()
                .find(|p| p.id == id)
                .map(|p| (p.x, p.y))
                .unwrap()
        };
        let gap = |a: &str, b: &str| (at(a).0 - at(b).0).hypot(at(a).1 - at(b).1);
        assert!(gap("a", "c") < gap("b", "c"));
    }

    #[test]
    fn no_agents_and_no_parent_cycles_do_not_hang() {
        assert!(layout(&[], 900.0, 600.0).is_empty());
        let looped = vec![agent("x", Some("y")), agent("y", Some("x"))];
        // Neither is a root, so nothing is placed, but it must return.
        let _ = layout(&looped, 900.0, 600.0);
    }

    #[test]
    fn a_tiny_canvas_does_not_panic() {
        let _ = layout(&swarm(), 10.0, 10.0);
    }
}
