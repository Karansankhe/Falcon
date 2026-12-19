//! The settings dialog: where the board connects, which agent a new run starts with, and how the
//! graph looks. It opens from the gear in the top bar or with Ctrl+, and closes with Escape or a
//! click outside it.
//!
//! The address and the token go together, so they have one Apply button, and Apply checks them
//! first: a mistake never cuts a working connection. The other settings apply at once.

use std::time::Instant;

use rune::{Color, El, ScrollSpec, TextEdit, Tx, col, el, row, text, text_input};

use crate::agent_spec::SpecView;
use crate::api::Command;
use crate::connection::{Connection, Reach};
use crate::design::{self, Tone, Variant};
use crate::model::State;
use crate::settings::{self, Endpoint, Source};

/// What the dialog is waiting for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Busy {
    #[default]
    Idle,
    Testing,
    Applying,
}

/// What the last Test or Apply found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A test finished.
    Tested(Reach),
    /// Apply could not use the address. The board still uses the old one.
    NotApplied(Reach),
    /// The board uses the new address and has saved it.
    Applied,
    /// Something is wrong with what the user typed, or with saving.
    Problem(String),
}

/// The dialog's own state.
#[derive(Clone, Debug)]
pub struct Form {
    pub open: bool,
    pub url: TextEdit,
    pub token: TextEdit,
    pub busy: Busy,
    pub outcome: Option<Outcome>,
    /// The agent whose spec the dialog shows: an index into `State::specs`.
    pub viewed: usize,
    pub detail: SpecView,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            open: false,
            url: TextEdit::new(""),
            token: TextEdit::new("").secure(),
            busy: Busy::Idle,
            outcome: None,
            viewed: 0,
            detail: SpecView::default(),
        }
    }
}

impl Form {
    /// The worker's answer to a Test or an Apply that did not work out.
    pub fn finish_test(&mut self, reach: Reach) {
        self.outcome = Some(if self.busy == Busy::Applying {
            Outcome::NotApplied(reach)
        } else {
            Outcome::Tested(reach)
        });
        self.busy = Busy::Idle;
    }

    /// The token as typed, or `None` when the field is empty.
    fn typed_token(&self) -> Option<String> {
        let token = self.token.text.trim();
        (!token.is_empty()).then(|| token.to_owned())
    }
}

impl State {
    /// Opens the dialog with the address and token the board uses now.
    pub fn open_settings(&mut self) {
        let mut url = TextEdit::new(self.endpoint.url.clone());
        // The address is the first thing a user changes, so the caret starts there.
        url.focused = true;
        self.form = Form {
            open: true,
            url,
            token: TextEdit::new(self.endpoint.token.clone().unwrap_or_default()).secure(),
            busy: Busy::Idle,
            outcome: None,
            viewed: self.spec,
            detail: SpecView::default(),
        };
        self.view_spec(self.spec);
    }

    /// Shows the spec of the agent at `index`.
    pub fn view_spec(&mut self, index: usize) {
        let Some(spec) = self.specs.get(index) else {
            return;
        };
        self.form.viewed = index;
        // The demo scenes have no files. They put a spec in the form themselves.
        if self.commands.is_some() {
            self.form.detail = SpecView::read(&spec.path);
        }
    }

    /// Closes the dialog and forgets the token it held.
    pub fn close_settings(&mut self) {
        self.form = Form::default();
    }

    /// The typed address and token, or a problem to show.
    fn typed_endpoint(&mut self) -> Option<(String, Option<String>)> {
        match settings::check_url(&self.form.url.text) {
            Ok(url) => Some((url, self.form.typed_token())),
            Err(problem) => {
                self.form.outcome = Some(Outcome::Problem(problem));
                None
            }
        }
    }

    /// Whether the typed address or token differs from what the board uses.
    fn form_changed(&self) -> bool {
        let url = self.form.url.text.trim().trim_end_matches('/');
        url != self.endpoint.url || self.form.typed_token() != self.endpoint.token
    }

    /// Asks the worker to check the typed address and token.
    pub fn test_connection(&mut self) {
        self.run_check(Busy::Testing);
    }

    /// Asks the worker to check the typed address and token, and to use them if they work.
    pub fn apply_connection(&mut self) {
        if self.form_changed() {
            self.run_check(Busy::Applying);
        }
    }

    fn run_check(&mut self, busy: Busy) {
        if self.form.busy != Busy::Idle {
            return;
        }
        let Some((base, token)) = self.typed_endpoint() else {
            return;
        };
        if self.commands.is_none() {
            self.form.outcome = Some(Outcome::Problem(
                "Demo data: nothing was tested.".to_owned(),
            ));
            return;
        }
        self.form.busy = busy;
        self.form.outcome = None;
        self.send(match busy {
            Busy::Applying => Command::Apply { base, token },
            _ => Command::Test { base, token },
        });
    }

    /// The worker uses this address now. The board drops what it showed from the old one.
    pub fn use_endpoint(&mut self, base: String, token: Option<String>) {
        self.endpoint = Endpoint {
            url: base.clone(),
            url_source: Source::Saved,
            token_source: if token.is_some() {
                Source::Saved
            } else {
                Source::Default
            },
            token: token.clone(),
        };
        self.base = base.clone();
        self.settings.daemon_url = Some(base);
        self.settings.token = token;
        self.runs.clear();
        self.agents.clear();
        self.lines.clear();
        self.pending.clear();
        self.activity.clear();
        self.run = None;
        self.agent = None;
        self.stats = None;
        self.stats_open = false;
        self.composing = None;
        self.queued = None;
        self.echo = None;
        self.flow.reset();
        // The worker has just reached the new address.
        self.connection = Connection::default();
        self.connection.observe(Reach::Online, Instant::now());
        self.status = "Connected to the new address.".to_owned();
        self.form.busy = Busy::Idle;
        self.form.outcome = Some(match self.settings.save() {
            Ok(()) => Outcome::Applied,
            Err(error) => Outcome::Problem(format!("The board uses it now, but {error}")),
        });
    }

    /// Writes the settings. A failure goes to the status line.
    fn save_settings(&mut self) {
        if let Err(error) = self.settings.save() {
            self.status = error;
        }
    }

    /// The agent that New run starts with, from now on.
    pub fn set_default_spec(&mut self, index: usize) {
        let Some(spec) = self.specs.get(index) else {
            return;
        };
        self.spec = index;
        self.settings.default_spec = Some(spec.name.clone());
        self.save_settings();
    }

    /// Picks the saved default agent, if it still exists.
    pub fn apply_default_spec(&mut self) {
        let wanted = self.settings.default_spec.as_deref();
        if let Some(index) = self
            .specs
            .iter()
            .position(|s| Some(s.name.as_str()) == wanted)
        {
            self.spec = index;
        }
    }

    pub fn toggle_minimap(&mut self) {
        self.settings.minimap = !self.settings.minimap;
        self.save_settings();
    }

    /// Puts every node back where the layout wants it.
    pub fn reset_layout(&mut self) {
        self.flow.reset();
        let canvas = self.canvas;
        self.flow.place(&self.agents, canvas);
    }
}

// --- view ---------------------------------------------------------------------------------------

/// The dialog is wide: the agent list and its spec sit beside the other settings.
const PANEL_W: f32 = 960.0;
const LEFT_W: f32 = 380.0;

fn label(words: &str) -> El {
    text(words)
        .font(design::SMALL_MEDIUM)
        .color(design::foreground())
}

fn hint(words: impl Into<String>) -> El {
    text(words.into())
        .font(design::XS)
        .color(design::muted_foreground())
        .wrap()
}

fn group(title: &str) -> El {
    text(title)
        .font(design::BADGE)
        .color(design::muted_foreground())
}

fn rule() -> El {
    el().w_full().h(1.0).fill(design::border())
}

fn field(input: El) -> El {
    row()
        .h(36.0)
        .px(10.0)
        .center_y()
        .radius(design::R_INPUT)
        .fill(design::background())
        .border(1.0, design::input_border())
        .child(input.grow(1.0).h(20.0))
}

fn switch(on: bool) -> El {
    let knob = el().size(16.0, 16.0).radius(8.0).fill(Color::WHITE);
    let row = row()
        .w(36.0)
        .h(20.0)
        .px(2.0)
        .center_y()
        .radius(10.0)
        .fill(if on {
            design::primary()
        } else {
            design::input_border()
        });
    if on {
        row.child(el().grow(1.0)).child(knob)
    } else {
        row.child(knob).child(el().grow(1.0))
    }
}

fn url_hint(source: Source) -> &'static str {
    match source {
        Source::Saved => "Where alineod listens. Saved in the board's settings.",
        Source::Environment => {
            "Where alineod listens. Now set by ALINEOD_URL. Apply saves your value."
        }
        Source::Default => "Where alineod listens. This is the default address.",
    }
}

fn token_hint(source: Source) -> &'static str {
    match source {
        Source::Saved => "Kept in a file only you can read. Leave it empty for no token.",
        Source::Environment => "Now set by ALINEOD_TOKEN. Apply saves your value.",
        Source::Default => "Leave it empty if alineod needs no token.",
    }
}

/// The line under the fields: what the last check found.
fn result_line(form: &Form) -> Option<El> {
    let (tone, headline, detail): (Tone, String, Option<String>) = match (form.busy, &form.outcome)
    {
        (Busy::Testing, _) => (Tone::Neutral, "Testing…".to_owned(), None),
        (Busy::Applying, _) => (
            Tone::Neutral,
            "Checking before it applies…".to_owned(),
            None,
        ),
        (Busy::Idle, None) => return None,
        (Busy::Idle, Some(Outcome::Tested(Reach::Online))) => (
            Tone::Ok,
            "Connected. alineod accepts this address and token.".to_owned(),
            None,
        ),
        (Busy::Idle, Some(Outcome::Applied)) => (
            Tone::Ok,
            "Saved. The board uses this address now.".to_owned(),
            None,
        ),
        (Busy::Idle, Some(Outcome::Problem(problem))) => (Tone::Bad, problem.clone(), None),
        (Busy::Idle, Some(Outcome::Tested(reach) | Outcome::NotApplied(reach))) => {
            let kept = matches!(form.outcome, Some(Outcome::NotApplied(_)));
            let (headline, fault): (&str, &str) = match reach {
                Reach::Rejected(fault) => ("alineod refused the token.", fault),
                Reach::Unreachable(fault) => ("Cannot reach alineod at this address.", fault),
                Reach::Online => ("Connected.", ""),
            };
            let detail = if kept {
                format!("The board keeps the old address. {fault}")
            } else {
                fault.to_owned()
            };
            (Tone::Bad, headline.to_owned(), Some(detail))
        }
    };
    let colors = tone.colors();
    let mut lines = col().grow(1.0).shrink().gap(2.0).child(
        text(headline)
            .font(design::SMALL_MEDIUM)
            .color(colors.text)
            .wrap(),
    );
    if let Some(detail) = detail.filter(|d| !d.is_empty()) {
        lines = lines.child(hint(crate::clip(&detail, 200)));
    }
    Some(
        row()
            .key("settings/result")
            .w_full()
            .gap(8.0)
            .child(design::dot(colors.text))
            .child(lines),
    )
}

fn connection_group(s: &State) -> El {
    let form = &s.form;
    let url = field(
        text_input(&form.url, design::BODY)
            .key("settings/url")
            .label("Daemon address")
            .single_line()
            .color(design::foreground())
            .on_edit(|s: &mut State| &mut s.form.url)
            .on_submit(|s: &mut State, _: &mut Tx| s.apply_connection()),
    );
    let token = field(
        text_input(&form.token, design::BODY)
            .key("settings/token")
            .label("Token")
            .single_line()
            .placeholder("No token", design::muted_foreground())
            .color(design::foreground())
            .on_edit(|s: &mut State| &mut s.form.token)
            .on_submit(|s: &mut State, _: &mut Tx| s.apply_connection()),
    );
    let reveal = el()
        .key("settings/reveal")
        .h(36.0)
        .px(10.0)
        .center()
        .radius(design::R_CHROME)
        .hover_fill(design::muted())
        .child(
            text(if form.token.is_revealed() {
                "Hide"
            } else {
                "Show"
            })
            .font(design::SMALL)
            .color(design::muted_foreground()),
        )
        .on_press(|s: &mut State| {
            let shown = s.form.token.is_revealed();
            s.form.token.set_revealed(!shown);
        });
    let apply = if s.form_changed() && form.busy == Busy::Idle {
        crate::pressable("settings/apply".to_owned(), "Apply", Variant::Solid, |s| {
            s.apply_connection();
        })
    } else {
        el().key("settings/apply")
            .h(30.0)
            .px(12.0)
            .center()
            .radius(design::R_CHROME)
            .fill(design::muted())
            .child(
                text("Apply")
                    .font(design::SMALL_MEDIUM)
                    .color(design::muted_foreground()),
            )
    };
    let test = crate::pressable("settings/test".to_owned(), "Test", Variant::Outline, |s| {
        s.test_connection()
    });
    let mut group = col()
        .w_full()
        .gap(6.0)
        .child(group("CONNECTION"))
        .child(label("Daemon address"))
        .child(url.w_full())
        .child(hint(url_hint(s.endpoint.url_source)))
        .child(el().h(4.0))
        .child(label("Token"))
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(token.grow(1.0))
                .child(reveal),
        )
        .child(hint(token_hint(s.endpoint.token_source)));
    if let Some(line) = result_line(form) {
        group = group.child(el().h(4.0)).child(line);
    }
    group.child(el().h(4.0)).child(
        row()
            .w_full()
            .gap(8.0)
            .child(el().grow(1.0))
            .child(test)
            .child(apply),
    )
}

/// A label and its value, one line each.
fn fact_row(label: &str, value: &str) -> El {
    row()
        .w_full()
        .gap(12.0)
        .child(
            text(label)
                .font(design::SMALL)
                .color(design::muted_foreground())
                .w(84.0),
        )
        .child(
            text(value)
                .font(design::SMALL.mono())
                .color(design::foreground())
                .grow(1.0)
                .shrink()
                .wrap(),
        )
}

fn section_label(words: &str) -> El {
    text(words)
        .font(design::BADGE)
        .color(design::muted_foreground())
        .pt(6.0)
}

/// The spec as the file says it.
fn spec_detail(detail: &SpecView) -> El {
    let mut page = col()
        .key("settings/spec-detail")
        .w_full()
        .grow(1.0)
        .shrink()
        .padding(14.0)
        .gap(8.0)
        .radius(design::R_INPUT)
        .fill(design::background())
        .border(1.0, design::border())
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    if let Some(problem) = &detail.problem {
        return page.child(hint(problem.clone()));
    }
    page = page.child(
        text(detail.title.clone())
            .font(design::SECTION)
            .color(design::foreground()),
    );
    if !detail.name.is_empty() {
        page = page.child(
            text(detail.name.clone())
                .font(design::XS.mono())
                .color(design::muted_foreground()),
        );
    }
    if !detail.description.is_empty() {
        page = page.child(
            text(detail.description.clone())
                .font(design::SMALL)
                .color(design::foreground())
                .wrap(),
        );
    }
    if !detail.facts.is_empty() {
        page = page.child(section_label("RUNS ON"));
        for (label, value) in &detail.facts {
            page = page.child(fact_row(label, value));
        }
    }
    if !detail.env.is_empty() {
        page = page.child(section_label("ENVIRONMENT"));
        for (name, value) in &detail.env {
            // A name can be long, so it sits above its value and does not share a line.
            page = page.child(
                col()
                    .w_full()
                    .gap(2.0)
                    .child(
                        text(name.clone())
                            .font(design::SMALL.mono())
                            .color(design::foreground()),
                    )
                    .child(
                        text(value.clone())
                            .font(design::XS.mono())
                            .color(design::muted_foreground())
                            .wrap(),
                    ),
            );
        }
    }
    if !detail.steps.is_empty() {
        page = page.child(section_label("SETUP"));
        for (number, step) in detail.steps.iter().enumerate() {
            let title = if step.name.is_empty() {
                format!("Step {}", number + 1)
            } else {
                format!("{}. {}", number + 1, step.name)
            };
            let command = match &step.folder {
                Some(folder) => format!("{folder} $ {}", step.run),
                None => format!("$ {}", step.run),
            };
            page = page.child(
                col()
                    .w_full()
                    .gap(4.0)
                    .child(
                        text(title)
                            .font(design::SMALL_MEDIUM)
                            .color(design::foreground()),
                    )
                    .child(
                        text(command)
                            .font(design::XS.mono())
                            .color(design::foreground())
                            .wrap()
                            .w_full()
                            .padding(8.0)
                            .radius(design::R_CHROME)
                            .fill(design::muted()),
                    ),
            );
        }
    }
    page
}

/// Whether new runs start with the agent at `index`. Before the user chooses, that is the
/// agent the New run screen has picked.
fn is_default(s: &State, index: usize) -> bool {
    match (&s.settings.default_spec, s.specs.get(index)) {
        (Some(name), Some(spec)) => *name == spec.name,
        (None, Some(_)) => index == s.spec,
        _ => false,
    }
}

fn spec_group(s: &State) -> El {
    let mut list = col()
        .key("settings/specs")
        .w_full()
        .h(124.0)
        .gap(2.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    if s.specs.is_empty() {
        list = list.child(hint("No agent is saved. Add one with `alineo add <url>`."));
    }
    for (index, spec) in s.specs.iter().enumerate() {
        let looked_at = index == s.form.viewed;
        let is_default = is_default(s, index);
        list = list.child(
            row()
                .key(format!("settings/spec/{}", spec.name))
                .w_full()
                .h(30.0)
                .px(10.0)
                .center_y()
                .radius(design::R_CHROME)
                .fill(if looked_at {
                    design::primary_soft()
                } else {
                    design::card_bg()
                })
                .hover_fill(design::muted())
                .child(
                    text(crate::clip(&spec.name, 44))
                        .font(design::SMALL_MEDIUM)
                        .color(if looked_at {
                            design::primary()
                        } else {
                            design::foreground()
                        })
                        .grow(1.0),
                )
                .child(
                    text(if is_default { "default" } else { "" })
                        .font(design::XS)
                        .color(design::muted_foreground()),
                )
                .on_press(move |s: &mut State| s.view_spec(index)),
        );
    }
    let viewed_is_default = is_default(s, s.form.viewed);
    let footer = if s.specs.is_empty() {
        None
    } else if viewed_is_default {
        Some(
            text("New runs start with this agent.")
                .font(design::SMALL)
                .color(design::muted_foreground()),
        )
        .map(|words| row().w_full().h(30.0).center_y().child(words))
    } else {
        let index = s.form.viewed;
        Some(row().w_full().child(el().grow(1.0)).child(crate::pressable(
            "settings/make-default".to_owned(),
            "Start new runs with this agent",
            Variant::Solid,
            move |s| s.set_default_spec(index),
        )))
    };
    col()
        .w_full()
        .grow(1.0)
        .shrink()
        .gap(8.0)
        .child(group("AGENTS"))
        .child(list)
        .child(spec_detail(&s.form.detail))
        .children(footer)
}

fn graph_group(s: &State) -> El {
    let minimap = row()
        .key("settings/minimap")
        .w_full()
        .center_y()
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(label("Minimap"))
                .child(hint("A small map in the corner of the graph.")),
        )
        .child(switch(s.settings.minimap))
        .on_press(|s: &mut State| s.toggle_minimap());
    let layout = row()
        .w_full()
        .center_y()
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(label("Node positions"))
                .child(hint("Dragged nodes go back to the automatic layout.")),
        )
        .child(crate::pressable(
            "settings/reset-layout".to_owned(),
            "Reset",
            Variant::Outline,
            |s| s.reset_layout(),
        ));
    col()
        .w_full()
        .gap(10.0)
        .child(group("GRAPH"))
        .child(minimap)
        .child(layout)
}

/// The dialog on its scrim, or `None` while it is closed.
pub fn view(s: &State) -> Option<El> {
    if !s.form.open {
        return None;
    }
    let path = settings::path().map_or_else(
        || "the alineo config folder".to_owned(),
        |p| p.display().to_string(),
    );
    let header = row()
        .w_full()
        .center_y()
        .child(
            text("Settings")
                .font(design::SECTION)
                .color(design::foreground())
                .grow(1.0),
        )
        .child(
            el().key("settings/close")
                .size(28.0, 28.0)
                .center()
                .radius(design::R_CHROME)
                .hover_fill(design::muted())
                .child(
                    text("×")
                        .font(design::SECTION)
                        .color(design::muted_foreground()),
                )
                .description("Close settings (Escape)")
                .on_press(|s: &mut State| s.close_settings()),
        );
    let left = col()
        .key("settings/left")
        .w(LEFT_W)
        .h_full()
        .gap(14.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(connection_group(s))
        .child(rule())
        .child(graph_group(s));
    let body = row()
        .w_full()
        .grow(1.0)
        .shrink()
        .gap(20.0)
        .child(left)
        .child(el().w(1.0).h_full().fill(design::border()))
        .child(spec_group(s));
    let panel = col()
        .key("settings")
        .w(PANEL_W)
        .h_full()
        .padding(20.0)
        .gap(14.0)
        .radius(design::R_CARD)
        .fill(design::card_bg())
        .border(1.0, design::border())
        .role("dialog")
        .label("Settings")
        .modal(true, |s: &mut State| s.close_settings())
        .child(header)
        .child(body)
        .child(hint(format!("Saved in {}", crate::clip(&path, 100))));
    Some(
        el().key("settings/scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(design::foreground().alpha(0.35))
            .padding(32.0)
            .center()
            .child(panel),
    )
}
