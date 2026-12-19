//! The swarm: every agent of the selected run as a node on the flow canvas, with a link from
//! each agent to its parent. `flow` moves and draws them. This module decides what a node says.

use std::time::Instant;

use rune::{Color, Cycle, El, col, el, row, text};

use crate::design::{self, Tone};
use crate::flow::{self, CIRCLE_LIFT, CIRCLE_R, Card, Link, NODE_H, NODE_W, ROOT_R};
use crate::model::{Agent, State};

/// The colour that tells an agent's state apart on its node.
fn state_color(state: &str) -> Color {
    design::state_tone(state).colors().text
}

/// Whether an agent is busy right now, so its node and its link show life.
fn is_busy(state: &str) -> bool {
    design::state_tone(state) == Tone::Ok && matches!(state, "running" | "working")
}

/// A circle's radius: the root is the biggest.
fn radius_of(agent: &Agent) -> f32 {
    if agent.parent.is_none() {
        ROOT_R
    } else {
        CIRCLE_R
    }
}

/// One agent's node: a circle with the first letter of its name, and its name and state under
/// it. A pulsing ring and a count show when it needs you.
fn node_body(s: &State, agent: &Agent) -> El {
    let on = s.agent.as_deref() == Some(agent.id.as_str());
    let asks = s.pending.iter().filter(|p| p.agent == agent.id).count();
    let is_root = agent.parent.is_none();
    let warn = Tone::Warn.colors();
    let tint = state_color(&agent.state);
    let ring = if asks > 0 { warn.text } else { tint };
    let radius = radius_of(agent);
    let diameter = radius * 2.0;
    let halo = diameter + 14.0;

    let initial: String = agent
        .name
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let mut letter =
        text(initial)
            .font(design::SECTION)
            .color(if on { design::primary() } else { tint });
    if is_busy(&agent.state) {
        letter = letter.cycle(Cycle {
            period: 1.6,
            phase: 0.0,
            stops: &[(0.0, 0.5), (0.5, 1.0), (1.0, 0.5)],
            still: 1.0,
            fps: Cycle::DISPLAY_RATE,
        });
    }

    let mut holder = el().key("holder").size(halo, halo).center();
    if asks > 0 {
        holder = holder.child(
            el().key("halo")
                .absolute(0.0, 0.0)
                .size(halo, halo)
                .radius(halo / 2.0)
                .border(3.0, warn.text)
                .cycle(Cycle {
                    period: 1.8,
                    phase: 0.0,
                    stops: &[(0.0, 0.1), (0.5, 0.9), (1.0, 0.1)],
                    still: 0.9,
                    fps: Cycle::DISPLAY_RATE,
                }),
        );
    } else if is_root {
        holder = holder.child(
            el().key("crown")
                .absolute(0.0, 0.0)
                .size(halo, halo)
                .radius(halo / 2.0)
                .border(1.0, tint.alpha(0.35)),
        );
    }
    holder = holder.child(
        el().key("disc")
            .size(diameter, diameter)
            .radius(radius)
            .center()
            .fill(if on {
                design::primary_soft()
            } else {
                design::card_bg()
            })
            .border(
                if on { 3.0 } else { 2.0 },
                if on { design::primary() } else { ring },
            )
            .hover_fill(design::primary_soft())
            .child(letter),
    );
    if asks > 0 {
        holder = holder.child(
            el().key("count")
                .absolute(halo - 18.0, 0.0)
                .size(18.0, 18.0)
                .radius(9.0)
                .center()
                .fill(warn.text)
                .child(
                    text(asks.to_string())
                        .font(design::BADGE)
                        .color(design::background()),
                ),
        );
    }

    let status = if asks > 0 {
        "needs you".to_owned()
    } else {
        design::state_label(&agent.state)
    };
    col()
        .key("node")
        .size(NODE_W, NODE_H)
        .gap(3.0)
        .center_y()
        // The circle's centre must sit CIRCLE_LIFT above the box centre.
        .child(el().key("lift").h(NODE_H / 2.0 - CIRCLE_LIFT - halo / 2.0))
        .child(holder)
        .child(
            // The label sits on paper, so a link that passes under it does not cut the text.
            col()
                .key("label")
                .center_y()
                .px(6.0)
                .py(1.0)
                .radius(6.0)
                .fill(design::paper())
                .child(
                    text(crate::clip(&agent.name, 20))
                        .font(design::SMALL_MEDIUM)
                        .color(if on {
                            design::primary()
                        } else {
                            design::foreground()
                        }),
                )
                .child(text(status).font(design::XS).color(if asks > 0 {
                    warn.text
                } else {
                    tint
                })),
        )
}

/// The swarm: every agent of the selected run as a node, with its links.
pub fn canvas(s: &State) -> El {
    let cards: Vec<Card> = s
        .agents
        .iter()
        .map(|agent| Card {
            id: agent.id.clone(),
            body: node_body(s, agent),
            tint: state_color(&agent.state),
        })
        .collect();
    let links: Vec<Link> = s
        .agents
        .iter()
        .filter_map(|agent| {
            let parent = agent.parent.clone()?;
            let chosen = s.agent.as_deref() == Some(agent.id.as_str())
                || s.agent.as_deref() == Some(parent.as_str());
            let from_radius = s
                .agents
                .iter()
                .find(|a| a.id == parent)
                .map_or(CIRCLE_R, radius_of);
            Some(Link {
                from: parent,
                to: agent.id.clone(),
                color: state_color(&agent.state),
                chosen,
                from_radius,
                to_radius: radius_of(agent),
            })
        })
        .collect();

    let mut area = flow::canvas(s, cards, &links);
    if s.agents.is_empty() {
        area = area.child(
            el().key("none")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center()
                .child(crate::empty(
                    "No agents yet",
                    "Pick a run in the sidebar to see its swarm.",
                )),
        );
    }
    let asking = s.pending.len();
    let mut header = row().gap(8.0).center_y().child(
        text(
            s.runs
                .iter()
                .find(|r| s.run.as_deref() == Some(r.id.as_str()))
                .map_or_else(|| "No run".to_owned(), |r| r.name.clone()),
        )
        .font(design::SECTION)
        .color(design::foreground()),
    );
    header = header.child(design::badge(
        format!("{} agents", s.agents.len()),
        Tone::Neutral,
    ));
    if asking > 0 {
        header = header.child(design::badge(format!("{asking} need you"), Tone::Warn));
    }
    if let Some(age) = s.connection.data_age(Instant::now()) {
        header = header.child(design::badge(
            format!("Out of date · {}", crate::connection::ago(age)),
            Tone::Warn,
        ));
    }
    if let Some(panel) = crate::stats_panel(
        s,
        if s.canvas[0] > 1.0 {
            s.canvas[0]
        } else {
            900.0
        },
    ) {
        area = area.child(panel);
    }
    area.child(
        row()
            .key("canvas-bar")
            .absolute(0.0, 0.0)
            .px(16.0)
            .py(14.0)
            .center_y()
            .child(header),
    )
}
