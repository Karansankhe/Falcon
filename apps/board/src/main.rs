//! FALCON board, prototype: a solo view of one alineod, in the alineo control-plane design system.
//! A sidebar (Board, Approvals), a top bar with the daemon's state, then cards: runs, the
//! selected run's agents, and the selected agent's transcript with its controls.
//!
//! `ALINEOD_URL` (default `http://127.0.0.1:4600`) and `ALINEOD_TOKEN` (optional) pick the
//! daemon. `--scene demo` shows made-up data with no daemon; add `--snap board.png` to render it.

mod agent_spec;
mod api;
mod connection;
mod design;
mod dialog;
mod flow;
mod model;
mod settings;
mod swarm;

use std::time::Instant;

use rune::{App, AppSpec, Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, el, row, text, text_input};

use api::{Client, Command};
use connection::Health;
use design::{Tone, Variant};
use model::{Decision, Delivery, Line, Pending, Section, State};
use settings::Settings;

const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/Inter-Regular.ttf"),
    include_bytes!("../assets/Inter-Medium.ttf"),
    include_bytes!("../assets/Inter-SemiBold.ttf"),
    include_bytes!("../assets/GeistMono-Regular.ttf"),
    include_bytes!("../assets/GeistMono-Medium.ttf"),
];
const LOGO: &[u8] = include_bytes!("../assets/logo.png");

/// `text` cut to `max` characters, with "…" when it was longer.
fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let head: String = text.chars().take(max).collect();
    format!("{head}…")
}

fn pressable(key: String, label: &str, variant: Variant, f: impl Fn(&mut State) + 'static) -> El {
    design::button(key, label, variant).on_press(f)
}

// --- shell ------------------------------------------------------------------------------------

fn logo(s: &State) -> El {
    let mark = match &s.logo {
        Some(img) => el()
            .size(24.0, 24.0)
            .radius(5.0)
            .clip_rounded(5.0)
            .pixels(img.pixels()),
        None => el().size(24.0, 24.0).radius(5.0).fill(design::primary()),
    };
    row()
        .gap(10.0)
        .center_y()
        .child(mark)
        .child(
            text("alineo")
                .font(design::LOGO)
                .color(design::foreground()),
        )
        .child(design::badge("board", Tone::Brand))
}

fn nav_item(s: &State, section: Section, label: &str, count: Option<El>) -> El {
    let on = s.section == section && !(section == Section::Board && s.composing.is_some());
    let mut item = row()
        .key(format!("nav/{label}"))
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(design::R_CHROME)
        .fill(if on {
            design::primary_soft()
        } else {
            design::card_bg()
        })
        .hover_fill(if on {
            design::primary_soft()
        } else {
            design::muted()
        })
        .child(
            text(label.to_owned())
                .font(design::BODY_MEDIUM)
                .color(if on {
                    design::primary()
                } else {
                    design::muted_foreground()
                })
                .grow(1.0),
        )
        .on_press(move |s: &mut State| {
            s.section = section;
            if section == Section::Board {
                s.composing = None;
            }
        });
    if let Some(badge) = count {
        item = item.child(badge);
    }
    item
}

/// The runs, under the nav: pick one to see its swarm.
fn run_list(s: &State) -> El {
    let mut list = col()
        .key("runs")
        .w_full()
        .grow(1.0)
        .shrink()
        .px(12.0)
        .pb(8.0)
        .gap(2.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            text("Runs")
                .font(design::BADGE)
                .color(design::muted_foreground())
                .px(10.0)
                .py(6.0),
        );
    for r in &s.runs {
        let id = r.id.clone();
        let on = s.composing.is_none() && s.run.as_deref() == Some(&r.id);
        list = list.child(
            row()
                .key(format!("run/{}", r.id))
                .w_full()
                .py(7.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(design::R_CHROME)
                .fill(if on {
                    design::primary_soft()
                } else {
                    design::card_bg()
                })
                .hover_fill(if on {
                    design::primary_soft()
                } else {
                    design::muted()
                })
                .child(design::dot(if r.open {
                    Tone::Ok.colors().text
                } else {
                    design::input_border()
                }))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .child(
                            text(r.name.clone())
                                .font(design::SMALL_MEDIUM)
                                .color(if on {
                                    design::primary()
                                } else {
                                    design::foreground()
                                })
                                .truncate(),
                        )
                        .child(
                            text(r.created.map(model::ago).unwrap_or_default())
                                .font(design::XS)
                                .color(design::muted_foreground()),
                        ),
                )
                .on_press(move |s: &mut State| s.select_run(id.clone())),
        );
    }
    list
}

/// The button under the nav that opens the new-run screen.
fn new_run_button(s: &State) -> El {
    let on = s.composing.is_some();
    row()
        .key("nav/new-run")
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(design::R_CHROME)
        .fill(if on {
            design::primary_soft()
        } else {
            design::card_bg()
        })
        .hover_fill(if on {
            design::primary_soft()
        } else {
            design::muted()
        })
        .child(text("+").font(design::BODY_MEDIUM).color(design::primary()))
        .child(
            text("New run")
                .font(design::BODY_MEDIUM)
                .color(design::primary())
                .grow(1.0),
        )
        .on_press(|s: &mut State| s.start_compose())
}

fn sidebar(s: &State) -> El {
    let approvals =
        (!s.pending.is_empty()).then(|| design::badge(s.pending.len().to_string(), Tone::Warn));
    let runs = (!s.runs.is_empty()).then(|| design::badge(s.runs.len().to_string(), Tone::Neutral));
    col()
        .w(232.0)
        .h_full()
        .fill(design::card_bg())
        .border_sides([0.0, 1.0, 0.0, 0.0], design::border())
        .child(design::bottom_rule(
            row().w_full().h(56.0).px(16.0).center_y().child(logo(s)),
        ))
        .child(
            col()
                .w_full()
                .padding(12.0)
                .gap(2.0)
                .child(nav_item(s, Section::Board, "Board", runs))
                .child(nav_item(s, Section::Approvals, "Approvals", approvals))
                .child(new_run_button(s)),
        )
        .child(run_list(s))
        .child(
            col()
                .w_full()
                .padding(16.0)
                .gap(4.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], design::border())
                .child(
                    text("alineod")
                        .font(design::SMALL_MEDIUM)
                        .color(design::foreground()),
                )
                .child(
                    text(s.base.clone())
                        .font(design::XS)
                        .color(design::muted_foreground())
                        .truncate(),
                ),
        )
}

fn topbar(s: &State) -> El {
    let open = s.runs.iter().filter(|r| r.open).count();
    let now = Instant::now();
    let health = s.connection.health(now);
    let (dot_color, label_color) = match health {
        Health::Connecting => (design::input_border(), design::muted_foreground()),
        Health::Online => (Tone::Ok.colors().text, design::muted_foreground()),
        Health::Reconnecting | Health::Degraded => {
            (Tone::Warn.colors().text, Tone::Warn.colors().text)
        }
        Health::Rejected => (Tone::Bad.colors().text, Tone::Bad.colors().text),
    };
    let detail = match s.connection.fault() {
        Some(fault) if matches!(health, Health::Reconnecting | Health::Rejected) => {
            format!("{} {fault}", health.advice())
        }
        _ => health.advice().to_owned(),
    };
    let mut state = row()
        .key("connection")
        .gap(6.0)
        .center_y()
        .role("status")
        .label(health.label())
        .description(detail)
        .child(design::dot(dot_color))
        .child(text(health.label()).font(design::XS).color(label_color));
    if let Some(age) = s.connection.data_age(now) {
        state = state.child(
            text(format!("· data from {}", connection::ago(age)))
                .font(design::XS.mono())
                .color(design::muted_foreground()),
        );
    }
    state = state.child(
        text(format!("· {open}/{} open", s.runs.len()))
            .font(design::XS.mono())
            .color(design::muted_foreground()),
    );
    let action = match health {
        Health::Reconnecting | Health::Degraded => Some(pressable(
            "connection/retry".to_owned(),
            "Retry now",
            Variant::Outline,
            |s| s.send(Command::Retry),
        )),
        Health::Rejected => Some(pressable(
            "connection/settings".to_owned(),
            "Open settings",
            Variant::Outline,
            State::open_settings,
        )),
        Health::Connecting | Health::Online => None,
    };
    design::bottom_rule(
        row()
            .w_full()
            .h(56.0)
            .px(24.0)
            .gap(12.0)
            .center_y()
            .fill(design::background()),
    )
    .child(
        text(clip(&s.status, 120))
            .font(design::SMALL)
            .color(design::muted_foreground())
            .grow(1.0)
            .truncate(),
    )
    .child(state)
    .children(action)
    .child(
        el().key("settings-open")
            .h(28.0)
            .px(10.0)
            .center()
            .radius(design::R_CHROME)
            .hover_fill(design::muted())
            .child(
                text("Settings")
                    .font(design::SMALL)
                    .color(design::muted_foreground()),
            )
            .description("Open settings (Ctrl+,)")
            .on_press(State::open_settings),
    )
    .child(
        el().key("close")
            .size(28.0, 28.0)
            .center()
            .radius(design::R_CHROME)
            .hover_fill(design::muted())
            .child(
                text("×")
                    .font(design::SECTION)
                    .color(design::muted_foreground()),
            )
            .description("Close the board (Ctrl+Shift+W)")
            .on_press(|_: &mut State, tx: &mut Tx| tx.quit()),
    )
}

/// Ctrl+, (Cmd+, on macOS). A punctuation key reaches the app as text with the shortcut
/// modifier held, and not as a command key like a letter does.
fn is_settings_chord(key: &KeyEvent) -> bool {
    let comma = key.is_command(',') || matches!(&key.key, Key::Text(text) if text == ",");
    comma && key.mods.cmd && !key.mods.shift && !key.mods.alt
}

/// Window-wide keys: Ctrl+Shift+W closes the board, Ctrl+, opens or closes the settings and
/// Ctrl+E edits the spec the settings show and Ctrl+S saves that edit.
fn window_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    if key.mods.shift && key.is_command('w') {
        tx.quit();
        return true;
    }
    if key.is_command('s') && !key.mods.shift && s.form.editor.is_some() {
        s.save_edit();
        return true;
    }
    if key.is_command('e') && !key.mods.shift && s.form.open && s.form.editor.is_none() {
        s.edit_spec();
        return true;
    }
    if is_settings_chord(key) {
        if s.form.open {
            s.close_settings();
        } else {
            s.open_settings();
        }
        return true;
    }
    false
}

fn page_header(title: &str, sub: String) -> El {
    col()
        .w_full()
        .gap(4.0)
        .child(
            text(title.to_owned())
                .font(design::PAGE)
                .color(design::foreground()),
        )
        .child(
            text(sub)
                .font(design::BODY)
                .color(design::muted_foreground()),
        )
}

fn card_header(title: &str, right: Option<El>) -> El {
    let mut r = row()
        .key("header")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(
            text(title.to_owned())
                .font(design::SECTION)
                .color(design::foreground())
                .grow(1.0)
                .truncate(),
        );
    if let Some(x) = right {
        r = r.child(x);
    }
    design::bottom_rule(r)
}

fn empty(title: &str, hint: &str) -> El {
    col()
        .key(format!("empty/{title}"))
        .w_full()
        .px(24.0)
        .py(40.0)
        .gap(4.0)
        .center()
        .child(
            text(title.to_owned())
                .font(design::BODY_MEDIUM)
                .color(design::foreground()),
        )
        .child(
            text(hint.to_owned())
                .font(design::BODY)
                .color(design::muted_foreground())
                .wrap(),
        )
}

// --- board ------------------------------------------------------------------------------------

fn message(l: &Line, i: usize) -> El {
    let key = format!("line/{i}");
    match l {
        // ChatPanel: the user's message is a dark bubble on the right.
        Line::User(x) => row()
            .key(key)
            .w_full()
            .pl(32.0)
            .child(el().grow(1.0))
            .child(
                col()
                    .shrink()
                    .px(12.0)
                    .py(8.0)
                    .radius(design::R_INPUT)
                    .fill(design::foreground())
                    .child(
                        text(clip(x, 2000))
                            .font(design::BODY)
                            .color(design::background())
                            .wrap(),
                    ),
            ),
        // ChatPanel: the agent's reply is a white bubble with a border.
        Line::Assistant {
            text: x,
            tools,
            error,
        } => {
            let mut c = col()
                .w_full()
                .gap(6.0)
                .px(12.0)
                .py(8.0)
                .radius(design::R_INPUT)
                .fill(design::background())
                .border(1.0, design::border());
            if !x.is_empty() {
                c = c.child(
                    text(clip(x, 4000))
                        .font(design::BODY)
                        .color(design::foreground())
                        .wrap(),
                );
            }
            if !tools.is_empty() {
                let mut chips = row().gap(4.0);
                for (k, t) in tools.iter().enumerate() {
                    chips =
                        chips.child(design::badge(t.clone(), Tone::Brand).key(format!("tool/{k}")));
                }
                c = c.child(chips);
            }
            if let Some(e) = error {
                c = c.child(
                    text(clip(e, 400))
                        .font(design::SMALL)
                        .color(design::primary())
                        .wrap(),
                );
            }
            row().key(key).w_full().pr(32.0).child(c)
        }
        // ChatPanel: a tool call is a mono card; errors take the brand colour.
        Line::Tool {
            name,
            text: x,
            is_error,
        } => row().key(key).w_full().pr(32.0).child(
            col()
                .w_full()
                .gap(4.0)
                .px(12.0)
                .py(8.0)
                .radius(design::R_CHROME)
                .fill(design::background())
                .border(1.0, design::border())
                .child(
                    text(name.clone())
                        .font(design::XS.mono())
                        .color(design::muted_foreground()),
                )
                .child(
                    text(clip(x, 600))
                        .font(design::XS.mono())
                        .color(if *is_error {
                            design::primary()
                        } else {
                            design::foreground()
                        })
                        .wrap(),
                ),
        ),
    }
}

fn transcript_card(s: &State) -> El {
    let selected = s.selected();
    let mut list = col()
        .key("transcript")
        .w_full()
        .grow(1.0)
        .shrink()
        .padding(12.0)
        .gap(10.0)
        .fill(design::muted())
        .scroll(ScrollSpec { stick_bottom: true });
    match &s.agent {
        None => {
            list = list.child(empty(
                "No agent selected",
                "Pick an agent to read what it did and talk to it.",
            ))
        }
        Some(_) if s.lines.is_empty() && s.echo.is_none() => {
            list = list.child(empty(
                "Nothing here yet",
                "Send a message to get it started.",
            ))
        }
        Some(_) => {
            for (i, l) in s.lines.iter().enumerate() {
                list = list.child(message(l, i));
            }
        }
    }
    // A message just sent shows at once, until the transcript has it.
    if let (Some(echo), Some(selected)) = (&s.echo, &s.agent)
        && &echo.agent == selected
    {
        list = list.child(message(&Line::User(echo.text.clone()), s.lines.len()));
    }
    // A message held until the reply ends shows where it will land, faded.
    if let (Some(queued), Some(selected)) = (&s.queued, &s.agent)
        && &queued.agent == selected
    {
        list = list.child(
            col()
                .key("queued")
                .w_full()
                .gap(4.0)
                .pl(32.0)
                .child(
                    row().w_full().child(el().grow(1.0)).child(
                        col()
                            .shrink()
                            .px(12.0)
                            .py(8.0)
                            .radius(design::R_INPUT)
                            .fill(design::foreground().alpha(0.45))
                            .child(
                                text(clip(&queued.text, 2000))
                                    .font(design::BODY)
                                    .color(design::background())
                                    .wrap(),
                            ),
                    ),
                )
                .child(
                    row().w_full().child(el().grow(1.0)).child(
                        text("Sends when the current reply ends")
                            .font(design::XS)
                            .color(design::muted_foreground()),
                    ),
                ),
        );
    }

    let title = selected
        .map(|a| a.name.clone())
        .unwrap_or_else(|| "Chat".to_owned());
    let mut header_right = row().gap(8.0).center_y();
    if let Some(a) = selected {
        if let (Some(_), Some(root)) = (&a.parent, s.root()) {
            let id = root.id.clone();
            header_right = header_right.child(
                el().key("back")
                    .h(26.0)
                    .px(10.0)
                    .center()
                    .radius(design::R_PILL)
                    .border(1.0, design::border())
                    .hover_fill(design::muted())
                    .child(
                        text(format!("← {}", clip(&root.name, 14)))
                            .font(design::XS)
                            .color(design::foreground()),
                    )
                    .on_press(move |s: &mut State| s.select_agent(id.clone())),
            );
        }
        header_right = header_right.child(design::status_badge(&a.state));
        let ended = a.has_ended();
        if !ended {
            header_right = header_right.child(
                el().key("menu")
                    .size(30.0, 30.0)
                    .center()
                    .radius(design::R_CHROME)
                    .hover_fill(design::muted())
                    .child(
                        text("•••")
                            .font(design::SMALL_MEDIUM)
                            .color(design::muted_foreground()),
                    )
                    .on_press(|s: &mut State| s.menu = !s.menu),
            );
        }
    }

    let mut card = design::card()
        .w(CHAT_W)
        .h_full()
        .child(card_header(&title, Some(header_right)));
    if s.menu
        && let Some(a) = selected
    {
        let id = a.id.clone();
        let paused = a.state == "paused";
        let id2 = id.clone();
        card = card.child(
            design::bottom_rule(
                row()
                    .key("menu-bar")
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .gap(8.0)
                    .center_y()
                    .fill(design::background()),
            )
            .child(if paused {
                el()
            } else {
                pressable(
                    "menu/pause".into(),
                    "Pause",
                    Variant::Outline,
                    move |s: &mut State| {
                        s.menu = false;
                        s.send(Command::Pause(id.clone()));
                    },
                )
            })
            .child(el().grow(1.0))
            .child(
                design::button("menu/end".into(), "End agent", Variant::Outline).on_press(
                    move |s: &mut State| {
                        s.menu = false;
                        s.send(Command::End(id2.clone()));
                    },
                ),
            ),
        );
    }
    let asks: Vec<El> = s
        .pending
        .iter()
        .filter(|p| s.agent.as_deref() == Some(p.agent.as_str()))
        .map(approval_card)
        .collect();
    if !asks.is_empty() {
        card = card.child(
            col()
                .key("asks")
                .w_full()
                .px(12.0)
                .pt(12.0)
                .gap(8.0)
                .children(asks),
        );
    }
    card = card.child(
        col().w_full().grow(1.0).shrink().padding(12.0).child(
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .radius(design::R_INPUT)
                .border(1.0, design::border())
                .clip_rounded(design::R_INPUT)
                .child(list),
        ),
    );

    let Some(a) = selected else { return card };
    let footer = col().key("composer").w_full().px(12.0).pb(12.0).gap(6.0);
    if a.state == "paused" {
        let id = a.id.clone();
        return card.child(
            footer.child(
                row()
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .gap(12.0)
                    .center_y()
                    .radius(design::R_INPUT)
                    .fill(Tone::Warn.colors().background)
                    .border(1.0, Tone::Warn.colors().border)
                    .child(
                        text("Paused. It keeps its work and waits for you.")
                            .font(design::SMALL)
                            .color(design::foreground())
                            .grow(1.0),
                    )
                    .child(pressable(
                        "composer/resume".into(),
                        "Resume",
                        Variant::Solid,
                        move |s: &mut State| s.send(Command::Resume(id.clone())),
                    )),
            ),
        );
    }
    if a.has_ended() {
        return card.child(
            footer.child(
                text("This agent has ended.")
                    .font(design::SMALL)
                    .color(design::muted_foreground()),
            ),
        );
    }
    let working = a.state == "running";
    let field = text_input(&s.input, design::BODY)
        .key("input")
        .label("Message")
        .single_line()
        .placeholder(
            if working {
                "Add to what it is doing…"
            } else {
                "Message this agent…"
            },
            design::muted_foreground(),
        )
        .color(design::foreground())
        .grow(1.0)
        .h(38.0)
        .px(12.0)
        .radius(design::R_INPUT)
        .fill(design::background())
        .border(1.0, design::input_border())
        .on_edit(|s: &mut State| &mut s.input)
        .on_submit(|s: &mut State, _: &mut Tx| s.submit(Delivery::AfterReply))
        .on_key_preview(|s: &mut State, k: &KeyEvent, _: &mut Tx| {
            let interrupt = matches!(k.key, Key::Enter) && (k.mods.ctrl || k.mods.cmd);
            if interrupt {
                s.submit(Delivery::Interrupt);
            }
            interrupt
        });
    let hint = if working {
        "Working. Enter sends after this reply · Ctrl+Enter interrupts it"
    } else {
        "Enter to send"
    };
    card.child(
        footer
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(field)
                    .child(pressable(
                        "composer/send".into(),
                        "Send",
                        Variant::Solid,
                        |s: &mut State| s.submit(Delivery::AfterReply),
                    )),
            )
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .center_y()
                    .child(if working {
                        design::dot(Tone::Ok.colors().text)
                    } else {
                        el()
                    })
                    .child(
                        text(hint)
                            .font(design::XS)
                            .color(design::muted_foreground()),
                    ),
            ),
    )
}

// --- swarm canvas -----------------------------------------------------------------------------

/// Width of the chat column. It is the same alone and beside the swarm, so the chat does not
/// reflow when the graph appears.
const CHAT_W: f32 = 560.0;
/// Width of the stats panel that opens over the swarm.
const STATS_W: f32 = 296.0;
/// A card centred in the page: the chat on its own, before there is a swarm to show.
fn centered(card: El) -> El {
    row()
        .w_full()
        .h_full()
        .child(el().grow(1.0))
        .child(card)
        .child(el().grow(1.0))
}

/// The board has three looks. The new-run screen and a run with one agent are a plain chat.
/// Once an agent has spawned another, the chat moves left and the swarm takes the rest.
fn board(s: &State) -> El {
    if s.composing.is_some() {
        return compose_screen(s);
    }
    if s.agents.len() > 1 {
        return row()
            .w_full()
            .h_full()
            .gap(16.0)
            .child(transcript_card(s))
            .child(swarm::canvas(s));
    }
    centered(transcript_card(s))
}

/// The new-run screen: a heading and one message box, in the middle of the page. The agent is
/// picked inside the box, in the corner beside Send.
fn compose_screen(s: &State) -> El {
    let sent = s.composing.as_ref().and_then(|c| c.sent.as_deref());
    let mut content = col().key("compose").w(640.0).gap(18.0);
    content = match sent {
        // After Start the message shows as a chat message while the agent gets ready.
        Some(prompt) => content
            .child(message(&Line::User(prompt.to_owned()), 0))
            .child(
                text("Starting the agent…")
                    .font(design::SMALL)
                    .color(design::muted_foreground()),
            ),
        None => content
            .child(
                text("What should it work on?")
                    .font(design::PAGE)
                    .color(design::foreground()),
            )
            // The list floats under the box, so opening it does not move the page.
            .child(col().w_full().child(composer_box(s)).child(spec_menu(s))),
    };
    col()
        .w_full()
        .h_full()
        .center()
        .child(el().grow(1.0))
        .child(content)
        .child(el().grow(1.6))
}

/// The box: the message on top, the agent and Send under it.
fn composer_box(s: &State) -> El {
    let spec = s.specs.get(s.spec);
    let ready = spec.is_some() && !s.input.text.trim().is_empty();
    let field = text_input(&s.input, design::BODY)
        .key("input")
        .label("First message")
        .single_line()
        .placeholder(
            "Describe the job. The agent starts working as soon as you send it.",
            design::muted_foreground(),
        )
        .color(design::foreground())
        .w_full()
        .h(40.0)
        .on_edit(|s: &mut State| &mut s.input)
        .on_submit(|s: &mut State, _: &mut Tx| s.submit(Delivery::AfterReply));

    let picker = match spec {
        None => text("No agent saved. Add one with `alineo add <url>`.")
            .font(design::XS)
            .color(design::muted_foreground()),
        Some(spec) => {
            let several = s.specs.len() > 1;
            let mut label = row()
                .key("picker")
                .h(28.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .radius(design::R_CHROME)
                .hover_fill(design::muted())
                .child(
                    text(clip(&spec.name, 36))
                        .font(design::SMALL_MEDIUM)
                        .color(design::foreground()),
                );
            if several {
                label = label
                    .child(text("▾").font(design::XS).color(design::muted_foreground()))
                    .on_press(|s: &mut State| s.spec_menu = !s.spec_menu);
            }
            label
        }
    };
    let send = el()
        .key("composer/start")
        .size(34.0, 34.0)
        .radius(17.0)
        .center()
        .fill(if ready {
            design::primary()
        } else {
            design::border()
        })
        .hover_fill(if ready {
            design::primary_hover()
        } else {
            design::border()
        })
        .child(text("↑").font(design::SECTION).color(design::background()))
        .on_press(|s: &mut State| s.submit(Delivery::AfterReply));

    col()
        .key("box")
        .w_full()
        .padding(14.0)
        .gap(8.0)
        .radius(16.0)
        .fill(design::card_bg())
        .border(1.0, design::input_border())
        .child(field)
        .child(
            row()
                .w_full()
                .center_y()
                .child(picker)
                .child(el().grow(1.0))
                .child(send),
        )
}

/// The agents to choose from, under the box while its picker is open.
fn spec_menu(s: &State) -> El {
    if !s.spec_menu {
        return el();
    }
    let mut list = col()
        .key("spec-menu")
        .absolute(0.0, 118.0)
        .w_full()
        .padding(6.0)
        .gap(2.0)
        .radius(12.0)
        .fill(design::card_bg())
        .border(1.0, design::border());
    for (i, spec) in s.specs.iter().enumerate() {
        let on = i == s.spec;
        list = list.child(
            row()
                .key(format!("spec/{}", spec.name))
                .w_full()
                .h(32.0)
                .px(10.0)
                .center_y()
                .radius(design::R_CHROME)
                .fill(if on {
                    design::primary_soft()
                } else {
                    design::card_bg()
                })
                .hover_fill(design::muted())
                .child(
                    text(spec.name.clone())
                        .font(design::SMALL_MEDIUM)
                        .color(if on {
                            design::primary()
                        } else {
                            design::foreground()
                        })
                        .grow(1.0),
                )
                .child(
                    text(if on { "✓" } else { "" })
                        .font(design::SMALL)
                        .color(design::primary()),
                )
                .on_press(move |s: &mut State| {
                    s.spec = i;
                    s.spec_menu = false;
                }),
        );
    }
    list
}

/// 1234567 as "1,234,567".
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// One "label … value" line of the stats panel.
fn fact(label: &str, value: impl Into<String>) -> El {
    row()
        .key(format!("fact/{label}"))
        .w_full()
        .gap(12.0)
        .child(
            text(label.to_owned())
                .font(design::XS)
                .color(design::muted_foreground())
                .w(86.0),
        )
        .child(
            text(value.into())
                .font(design::SMALL)
                .color(design::foreground())
                .grow(1.0)
                .wrap(),
        )
}

/// What alineod knows about the selected agent, over the right edge of the swarm.
fn stats_panel(s: &State, canvas_width: f32) -> Option<El> {
    if !s.stats_open {
        return None;
    }
    let agent = s.selected()?;
    let parent = agent
        .parent
        .as_ref()
        .and_then(|p| s.agents.iter().find(|a| &a.id == p))
        .map_or_else(|| "none, this is the root".to_owned(), |p| p.name.clone());
    let children = s
        .agents
        .iter()
        .filter(|a| a.parent.as_ref() == Some(&agent.id))
        .count();
    let asks = s.pending.iter().filter(|p| p.agent == agent.id).count();
    let mut body = col().w_full().gap(10.0).padding(14.0);
    body = body
        .child(fact("Spec", agent.spec.clone()))
        .child(fact("Parent", parent))
        .child(fact("Spawned", format!("{children} agents")));
    if asks > 0 {
        body = body.child(fact("Waiting", format!("{asks} for you")));
    }
    match s.stats.as_ref().filter(|st| st.agent == agent.id) {
        None => {
            body = body.child(
                text("Loading stats…")
                    .font(design::XS)
                    .color(design::muted_foreground()),
            );
        }
        Some(st) => {
            if let Some(created) = st.created {
                body = body.child(fact("Started", model::ago(created)));
            }
            body = body
                .child(fact(
                    "Messages",
                    format!(
                        "{} sent, {} replies",
                        st.user_messages, st.assistant_messages
                    ),
                ))
                .child(fact("Tool calls", thousands(st.tool_calls)))
                .child(fact(
                    "Tokens",
                    format!(
                        "{} ({} in, {} out)",
                        thousands(st.tokens_total),
                        thousands(st.tokens_in),
                        thousands(st.tokens_out)
                    ),
                ))
                .child(fact("Cost", format!("${:.4}", st.cost)));
            if let Some(percent) = st.context_percent {
                body = body.child(fact("Context", format!("{percent:.1}% used")));
            }
            if let Some(outcome) = &st.outcome {
                body = body.child(fact("Last turn", outcome.clone()));
            }
        }
    }
    Some(
        design::card()
            .key("stats")
            .absolute((canvas_width - STATS_W - 16.0).max(16.0), 64.0)
            .w(STATS_W)
            .child(card_header(
                &agent.name,
                Some(
                    el().key("stats/close")
                        .size(26.0, 26.0)
                        .center()
                        .radius(design::R_CHROME)
                        .hover_fill(design::muted())
                        .child(
                            text("×")
                                .font(design::SECTION)
                                .color(design::muted_foreground()),
                        )
                        .on_press(|s: &mut State| s.set_stats_open(false)),
                ),
            ))
            .child(body),
    )
}

/// A button that answers one approval request.
fn answer_button(p: &Pending, decision: Decision, label: &str, variant: Variant) -> El {
    let (agent, id) = (p.agent.clone(), p.request_id.clone());
    pressable(
        format!("{}/{}", p.request_id, decision.wire_name()),
        label,
        variant,
        move |s: &mut State| {
            s.status = format!("Answering {id}…");
            s.send(Command::Answer {
                agent: agent.clone(),
                request_id: id.clone(),
                decision,
            });
        },
    )
}

/// An approval request in the agent panel: what it wants, and the three answers.
fn approval_card(p: &Pending) -> El {
    let warn = Tone::Warn.colors();
    let what = p.title.clone().unwrap_or_else(|| p.target.clone());
    col()
        .key(format!("ask/{}", p.request_id))
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .radius(design::R_INPUT)
        .fill(warn.background)
        .border(1.0, warn.border)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(design::badge(p.tool.clone(), Tone::Warn))
                .child(
                    text("Waiting for you")
                        .font(design::SMALL_MEDIUM)
                        .color(design::foreground()),
                ),
        )
        .child(
            text(clip(&what, 300))
                .font(design::SMALL)
                .color(design::foreground())
                .wrap(),
        )
        .child(
            row()
                .gap(6.0)
                .child(answer_button(
                    p,
                    Decision::Once,
                    "Allow once",
                    Variant::Solid,
                ))
                .child(answer_button(
                    p,
                    Decision::Always,
                    "Always",
                    Variant::Outline,
                ))
                .child(answer_button(p, Decision::Reject, "Deny", Variant::Outline)),
        )
}

// --- approvals --------------------------------------------------------------------------------

fn approvals(s: &State) -> El {
    let count = design::badge(
        s.pending.len().to_string(),
        if s.pending.is_empty() {
            Tone::Neutral
        } else {
            Tone::Warn
        },
    );
    let mut list = design::card()
        .w_full()
        .max_w(880.0)
        .child(card_header("Waiting for you", Some(count)));
    if s.pending.is_empty() {
        list = list.child(empty(
            "Nothing to approve",
            "Tool calls and network requests that need you show up here.",
        ));
    }
    for (i, p) in s.pending.iter().enumerate() {
        let what = p.title.clone().unwrap_or_else(|| p.target.clone());
        let answer = |decision: Decision, label: &str, variant: Variant| {
            answer_button(p, decision, label, variant)
        };
        let mut r = row()
            .key(format!("pending/{}", p.request_id))
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .gap(4.0)
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(design::badge(p.tool.clone(), Tone::Warn))
                            .child(
                                text(what)
                                    .font(design::BODY_MEDIUM)
                                    .color(design::foreground())
                                    .truncate(),
                            ),
                    )
                    .child(
                        text(if p.agent_name == p.run_name {
                            format!("{} asks", p.agent_name)
                        } else {
                            format!("{} asks, in the {} run", p.agent_name, p.run_name)
                        })
                        .font(design::XS)
                        .color(design::muted_foreground())
                        .truncate(),
                    ),
            )
            .child(answer(Decision::Reject, "Deny", Variant::Outline))
            .child(answer(Decision::Always, "Always allow", Variant::Outline))
            .child(answer(Decision::Once, "Allow once", Variant::Solid));
        if i > 0 {
            r = r.border_sides([1.0, 0.0, 0.0, 0.0], design::border());
        }
        list = list.child(r);
    }
    col()
        .w_full()
        .h_full()
        .gap(20.0)
        .child(page_header(
            "Approvals",
            "Requests your agents are paused on. Each answer goes straight to alineod.".to_owned(),
        ))
        .child(list)
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let page = match s.section {
        Section::Board => board(s),
        Section::Approvals => approvals(s),
    };
    let shell = row()
        .w_full()
        .h_full()
        .fill(design::background())
        .child(sidebar(s))
        .child(
            col().grow(1.0).shrink().h_full().child(topbar(s)).child(
                col()
                    .w_full()
                    .grow(1.0)
                    .shrink()
                    .padding(if s.section == Section::Board {
                        16.0
                    } else {
                        24.0
                    })
                    .child(page),
            ),
        );
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(shell)
        .children(dialog::view(s))
}

fn main() {
    // A saved choice wins over an environment variable. A broken settings file is not
    // overwritten: the board says so, uses the environment and the defaults, and leaves it.
    let (saved, saved_error) = match Settings::load() {
        Ok(saved) => (saved, None),
        Err(error) => (Settings::default(), Some(error)),
    };
    let endpoint = settings::resolve(
        &saved,
        std::env::var("ALINEOD_URL").ok(),
        std::env::var("ALINEOD_TOKEN").ok(),
    );
    let (base, token) = (endpoint.url.clone(), endpoint.token.clone());
    // Snapshots and the demo scenes need no daemon and must not wait on the network.
    let offline = std::env::args().any(|a| a == "--snap" || a == "--tree" || a == "--scene");
    let mut spec = AppSpec::<State> {
        scenes: &[
            ("demo", model::demo),
            ("approvals", model::demo_approvals),
            ("compose", model::demo_compose),
            ("compose-menu", model::demo_compose_menu),
            ("starting", model::demo_starting),
            ("solo", model::demo_solo),
            ("stats", model::demo_stats),
            ("queued", model::demo_queued),
            ("sent", model::demo_sent),
            ("paused", model::demo_paused),
            ("offline", model::demo_offline),
            ("rejected", model::demo_rejected),
            ("degraded", model::demo_degraded),
            ("settings", model::demo_settings),
            ("settings-error", model::demo_settings_error),
            ("settings-edit", model::demo_settings_edit),
            ("settings-edit-error", model::demo_settings_edit_error),
        ],
        on_key: Some(window_key),
        fonts: FONTS,
        families: ("Inter", "Geist Mono"),
        ..AppSpec::new("alineo board", (1360.0, 820.0), || unreachable!(), view)
    };
    spec.setup = Some(|s: &mut State, waker| {
        let cache = s.cache.insert(rune::ImageCache::new(waker));
        s.logo = Some(cache.load(LOGO));
    });
    // The logo decodes off the UI thread; redraw once when it lands.
    spec.poll = Some(|s: &mut State, _, _| {
        let landed = !s.logo_shown && s.logo.as_ref().is_some_and(|l| l.size().is_some());
        if landed {
            s.logo_shown = true;
        }
        landed
    });
    let app = App::new(spec);
    if offline {
        let b = base.clone();
        app.init(move || State::new(b, None)).run();
        return;
    }
    let (commands, received) = std::sync::mpsc::channel();
    let client = Client::new(base.clone(), token);
    let handle = app.handle();
    std::thread::spawn(move || api::work(client, received, handle));
    app.init(move || {
        let mut state = State::new(base, Some(commands));
        state.endpoint = endpoint;
        state.settings = saved;
        if let Some(error) = saved_error {
            state.status = error;
        }
        state.specs = model::load_specs();
        state.apply_default_spec();
        state
    })
    .run();
}
