//! What the board knows. The worker in `api.rs` fills it; the view only reads it.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use rune::{Image, ImageCache, TextEdit};

use crate::agent_spec::SpecView;
use crate::api::Command;
use crate::connection::{Connection, Reach};
use crate::dialog::{Busy, Form, Outcome};
use crate::flow::Flow;
use crate::settings::{self, Endpoint, Settings, Source};

#[derive(Clone)]
pub struct Run {
    pub id: String,
    pub open: bool,
    /// The root agent's spec name: alineod gives a run no name of its own.
    pub name: String,
    /// Epoch milliseconds.
    pub created: Option<f64>,
}

#[derive(Clone)]
pub struct Agent {
    pub id: String,
    pub parent: Option<String>,
    pub state: String,
    pub spec: String,
    /// The spec name, with "#2", "#3" when siblings share one.
    pub name: String,
}

impl Agent {
    /// Whether the agent can take no more messages. alineod keeps `outcome` from the last
    /// finished turn on an agent that is working again, so only the state tells.
    pub fn has_ended(&self) -> bool {
        matches!(self.state.as_str(), "aborted" | "lost" | "failed")
    }
}

/// One entry of an agent's transcript.
pub enum Line {
    User(String),
    Assistant {
        text: String,
        tools: Vec<String>,
        error: Option<String>,
    },
    Tool {
        name: String,
        text: String,
        is_error: bool,
    },
}

/// A tool call or network request an agent is paused on until the user answers it.
pub struct Pending {
    pub run_name: String,
    pub agent: String,
    pub agent_name: String,
    pub request_id: String,
    pub tool: String,
    pub target: String,
    pub title: Option<String>,
}

/// The user's answer to a [`Pending`] request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    Once,
    Always,
    Reject,
}

impl Decision {
    /// The name alineod's permission route expects.
    pub fn wire_name(self) -> &'static str {
        match self {
            Decision::Once => "once",
            Decision::Always => "always",
            Decision::Reject => "reject",
        }
    }
}

/// How a typed message reaches a working agent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delivery {
    /// Enter: send now when the agent is free, or hold it until the current reply ends.
    AfterReply,
    /// Ctrl+Enter: put it into the reply being written now.
    Interrupt,
}

/// A message held until its agent finishes the reply it is writing.
pub struct Queued {
    pub agent: String,
    pub text: String,
}

/// A message already sent whose line has not come back in the transcript yet. The board shows it
/// at once, so a send feels instant.
pub struct Echo {
    pub agent: String,
    pub text: String,
    /// How many of the agent's user lines the board had when it sent. The echo goes away when
    /// the transcript has more.
    pub user_lines: usize,
    pub at: std::time::Instant,
}

/// How long an echo may wait for its transcript line.
const ECHO_LIFETIME: std::time::Duration = std::time::Duration::from_secs(8);

/// An agent spec saved on this machine (`alineo add`), which a new run can start from.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub name: String,
    pub path: PathBuf,
}

/// The new-run screen. It holds the prompt while the run starts, so the screen can show it.
pub struct Compose {
    pub sent: Option<String>,
}

/// What alineod reports about one agent's session, for the stats panel.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Stats {
    pub agent: String,
    pub spec: String,
    /// Epoch milliseconds.
    pub created: Option<f64>,
    pub outcome: Option<String>,
    pub user_messages: u64,
    pub assistant_messages: u64,
    pub tool_calls: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub tokens_total: u64,
    pub cost: f64,
    /// How much of the model's context window is used, in percent.
    pub context_percent: Option<f64>,
}

/// The saved agent specs, newest name last. `ALINEO_AGENTS_DIR` overrides the folder, which
/// is `~/.config/alineo/agents` otherwise: where `alineo add` puts them.
pub fn load_specs() -> Vec<Spec> {
    let dir = std::env::var_os("ALINEO_AGENTS_DIR")
        .map(PathBuf::from)
        .or_else(|| Some(settings::config_dir()?.join("agents")));
    let Some(entries) = dir.and_then(|d| std::fs::read_dir(d).ok()) else {
        return Vec::new();
    };
    let mut specs: Vec<Spec> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|path| {
            let named = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|v| v.get("name")?.as_str().map(str::to_owned));
            let name = named.unwrap_or_else(|| {
                path.file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
            });
            Spec { name, path }
        })
        .collect();
    specs.sort_by(|a, b| a.name.cmp(&b.name));
    specs
}

/// The page the sidebar shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Board,
    Approvals,
}

/// Everything the board shows. The worker in `api.rs` fills it; the view only reads it.
pub struct State {
    pub section: Section,
    pub cache: Option<ImageCache>,
    pub logo: Option<Image>,
    pub logo_shown: bool,
    pub base: String,
    /// The address and token in use, and where each came from.
    pub endpoint: Endpoint,
    /// What the user saved in the settings dialog.
    pub settings: Settings,
    /// The settings dialog.
    pub form: Form,
    /// What the board knows about its link to alineod.
    pub connection: Connection,
    /// A note about the last action. The connection has its own mark in the top bar.
    pub status: String,
    pub runs: Vec<Run>,
    pub agents: Vec<Agent>,
    pub lines: Vec<Line>,
    pub pending: Vec<Pending>,
    pub activity: VecDeque<String>,
    pub run: Option<String>,
    pub agent: Option<String>,
    pub input: TextEdit,
    /// A message typed while the agent was working: it goes out when the reply ends.
    pub queued: Option<Queued>,
    /// A message just sent, shown before alineod's transcript has it.
    pub echo: Option<Echo>,
    /// The agent menu (pause, end) under the chat header.
    pub menu: bool,
    /// The agent specs a new run can start from.
    pub specs: Vec<Spec>,
    /// Which of `specs` the new-run screen has picked.
    pub spec: usize,
    /// The agent list under the new-run box is open.
    pub spec_menu: bool,
    /// `Some` while the new-run screen is open.
    pub composing: Option<Compose>,
    /// The stats panel beside the swarm is open.
    pub stats_open: bool,
    /// The selected agent's stats, while the panel is open.
    pub stats: Option<Stats>,
    /// The swarm canvas's size in points, as last laid out.
    pub canvas: [f32; 2],
    /// The flow canvas: node positions and the camera.
    pub flow: Flow,
    /// `None` in headless scenes, which have no worker.
    pub commands: Option<Sender<Command>>,
}

impl State {
    /// An empty board for the alineod at `base`.
    pub fn new(base: String, commands: Option<Sender<Command>>) -> Self {
        State {
            section: Section::Board,
            cache: None,
            logo: None,
            logo_shown: false,
            endpoint: Endpoint {
                url: base.clone(),
                url_source: Source::Default,
                token: None,
                token_source: Source::Default,
            },
            base,
            settings: Settings::default(),
            form: Form::default(),
            connection: Connection::default(),
            status: String::new(),
            runs: Vec::new(),
            agents: Vec::new(),
            lines: Vec::new(),
            pending: Vec::new(),
            activity: VecDeque::new(),
            run: None,
            agent: None,
            input: TextEdit::new(""),
            queued: None,
            echo: None,
            menu: false,
            specs: Vec::new(),
            spec: 0,
            spec_menu: false,
            composing: None,
            stats_open: false,
            stats: None,
            canvas: [0.0, 0.0],
            flow: Flow::default(),
            commands,
        }
    }

    /// Hands a command to the worker. In demo scenes there is none, so it only says so.
    pub fn send(&mut self, command: Command) {
        let Some(commands) = &self.commands else {
            self.status = "Demo data: nothing was sent.".to_owned();
            return;
        };
        if commands.send(command).is_err() {
            self.status = "The worker stopped. Restart the board.".to_owned();
        }
    }

    /// Adds a line to the top of Activity, keeping the newest 40.
    pub fn log(&mut self, line: String) {
        self.activity.push_front(line);
        self.activity.truncate(40);
    }

    /// Shows a run's agents. Its old agents and transcript are cleared until the worker
    /// refills them.
    pub fn select_run(&mut self, id: String) {
        self.composing = None;
        self.set_stats_open(false);
        self.run = Some(id.clone());
        // With no worker (the demo scene) nothing would refill these, so keep them.
        if self.commands.is_some() {
            self.agent = None;
            self.agents.clear();
            self.flow.reset();
            self.lines.clear();
        }
        self.send(Command::SelectRun(Some(id)));
    }

    /// Shows an agent's transcript and closes its menu.
    pub fn select_agent(&mut self, id: String) {
        self.agent = Some(id.clone());
        self.menu = false;
        if self.commands.is_some() {
            self.lines.clear();
        }
        self.send(Command::SelectAgent(Some(id)));
    }

    /// Opens or closes the stats panel, and tells the worker whether to fetch stats.
    pub fn set_stats_open(&mut self, open: bool) {
        if self.stats_open == open {
            return;
        }
        self.stats_open = open;
        if !open {
            self.stats = None;
        }
        // Keep every node in view beside the panel, or in the whole canvas once it closes.
        if !self.flow.nodes.is_empty() && self.canvas[0] > 1.0 {
            let room = self.flow_room();
            self.flow.fit(room);
        }
        self.send(Command::Stats(open));
    }

    /// The part of the swarm canvas free of the stats panel: where nodes should show.
    pub fn flow_room(&self) -> [f32; 2] {
        let beside = self.canvas[0] - crate::STATS_W - 32.0;
        if self.stats_open && beside >= 260.0 {
            [beside, self.canvas[1]]
        } else {
            self.canvas
        }
    }

    /// A node was clicked: its chat shows on the left and its stats open on the right.
    pub fn open_node(&mut self, id: String) {
        self.select_agent(id);
        self.set_stats_open(true);
    }

    /// Opens the new-run screen.
    pub fn start_compose(&mut self) {
        self.section = Section::Board;
        self.composing = Some(Compose { sent: None });
        self.spec_menu = false;
        self.input = TextEdit::new("");
        self.menu = false;
        self.set_stats_open(false);
        self.specs = load_specs();
        self.spec = self.spec.min(self.specs.len().saturating_sub(1));
    }

    /// The root agent of the shown run, if the board has it.
    pub fn root(&self) -> Option<&Agent> {
        self.agents.iter().find(|a| a.parent.is_none())
    }

    /// The selected agent, if the board has it.
    pub fn selected(&self) -> Option<&Agent> {
        let id = self.agent.as_ref()?;
        self.agents.iter().find(|a| &a.id == id)
    }

    /// Sends what is in the message box to the selected agent, then clears the box.
    pub fn submit(&mut self, delivery: Delivery) {
        if self.composing.is_some() {
            self.start_run();
            return;
        }
        let text = self.input.text.trim().to_owned();
        let Some(agent) = self.agent.clone() else {
            return;
        };
        if text.is_empty() {
            return;
        }
        self.input = TextEdit::new("");
        let working = self.selected().is_some_and(|a| a.state == "running");
        match (working, delivery) {
            (true, Delivery::Interrupt) => {
                self.status = "Interrupting…".to_owned();
                self.show_sent(&agent, &text);
                self.send(Command::Interrupt { agent, text });
            }
            (true, Delivery::AfterReply) => self.queued = Some(Queued { agent, text }),
            (false, _) => {
                self.status = "Sending…".to_owned();
                self.show_sent(&agent, &text);
                self.send(Command::Prompt { agent, text });
            }
        }
    }

    /// Starts a run from the picked spec with what is in the message box as its first prompt.
    fn start_run(&mut self) {
        let text = self.input.text.trim().to_owned();
        if text.is_empty() || self.composing.as_ref().is_some_and(|c| c.sent.is_some()) {
            return;
        }
        let Some(spec) = self.specs.get(self.spec).cloned() else {
            self.status = "No agent spec is saved. Add one with `alineo add <url>`.".to_owned();
            return;
        };
        if let Some(compose) = &mut self.composing {
            compose.sent = Some(text.clone());
        }
        self.input = TextEdit::new("");
        self.status = format!("Starting {}…", spec.name);
        self.send(Command::StartRun {
            spec: spec.path,
            prompt: text,
        });
    }

    /// alineod accepted the run: leave the new-run screen for the run's chat.
    pub fn run_started(&mut self, run: String, agent: String, prompt: &str) {
        self.composing = None;
        self.run = Some(run);
        self.agent = Some(agent.clone());
        self.agents.clear();
        self.lines.clear();
        self.queued = None;
        self.show_sent(&agent, prompt);
        self.status = "Started. The agent is getting ready.".to_owned();
    }

    /// alineod refused the run: give the prompt back so nothing is lost.
    pub fn run_failed(&mut self, prompt: String, error: String) {
        if let Some(compose) = &mut self.composing {
            compose.sent = None;
        }
        self.input = TextEdit::new(&prompt);
        self.status = error;
    }

    /// Shows a message and the working state before alineod confirms either. The next refresh
    /// replaces both with the real ones.
    fn show_sent(&mut self, agent: &str, text: &str) {
        let user_lines = self
            .lines
            .iter()
            .filter(|l| matches!(l, Line::User(_)))
            .count();
        self.echo = Some(Echo {
            agent: agent.to_owned(),
            text: text.to_owned(),
            user_lines,
            at: std::time::Instant::now(),
        });
        if let Some(a) = self.agents.iter_mut().find(|a| a.id == agent) {
            "running".clone_into(&mut a.state);
        }
    }

    /// Drops the echo once the transcript holds the message, or when the send failed.
    pub fn settle_echo(&mut self) {
        let user_lines = self
            .lines
            .iter()
            .filter(|l| matches!(l, Line::User(_)))
            .count();
        if self.echo.as_ref().is_some_and(|e| {
            user_lines > e.user_lines
                    // A steer may not appear as a user line, so the echo must not outlive a refresh or two.
                    || e.at.elapsed() > ECHO_LIFETIME
                    || self.agent.as_ref() != Some(&e.agent)
        }) {
            self.echo = None;
        }
    }

    /// Picks something to show when nothing is picked: the newest run, then its root agent. The
    /// board opens on a swarm, not on an empty page.
    pub fn pick_defaults(&mut self) {
        if self.composing.is_some() {
            return;
        }
        if self.run.is_none()
            && let Some(run) = self.runs.first()
        {
            let id = run.id.clone();
            self.select_run(id);
            return;
        }
        if self.agent.is_none()
            && let Some(agent) = self
                .agents
                .iter()
                .find(|a| a.parent.is_none())
                .or(self.agents.first())
        {
            let id = agent.id.clone();
            self.select_agent(id);
        }
    }

    /// Sends a held message once its agent has stopped working.
    pub fn flush_queue(&mut self) {
        let Some(queued) = &self.queued else { return };
        let free = self
            .agents
            .iter()
            .any(|a| a.id == queued.agent && a.state != "running");
        if free && let Some(Queued { agent, text }) = self.queued.take() {
            self.show_sent(&agent, &text);
            self.send(Command::Prompt { agent, text });
        }
    }
}

/// A board full of made-up data, for headless screenshots (`--snap board.png --scene demo`).
pub fn demo(s: &mut State) {
    s.connection.observe(Reach::Online, Instant::now());
    s.status = "Connected.".to_owned();
    s.runs = (0..4)
        .map(|i| Run {
            id: format!("run_{i}a7f3c91"),
            open: i < 2,
            name: [
                "lead-reviewer",
                "docs-writer",
                "lead-reviewer",
                "bug-triage",
            ][i]
                .to_owned(),
            created: Some(now_millis() - [4.0, 38.0, 190.0, 1500.0][i] * 60_000.0),
        })
        .collect();
    s.run = Some("run_0a7f3c91".to_owned());
    let mk = |id: &str, parent: Option<&str>, state: &str, spec: &str| Agent {
        id: id.to_owned(),
        parent: parent.map(str::to_owned),
        state: state.to_owned(),
        spec: spec.to_owned(),
        name: spec.to_owned(),
    };
    s.agents = vec![
        mk("agt_lead0001", None, "running", "lead-reviewer"),
        mk(
            "agt_rev10002",
            Some("agt_lead0001"),
            "running",
            "security-review",
        ),
        mk(
            "agt_rev20003",
            Some("agt_lead0001"),
            "paused",
            "perf-review",
        ),
        mk("agt_rev30004", Some("agt_lead0001"), "done", "api-review"),
        mk(
            "agt_sub10005",
            Some("agt_rev10002"),
            "running",
            "fetch-advisories",
        ),
        mk("agt_sub10006", Some("agt_rev10002"), "done", "scan-deps"),
        mk(
            "agt_sub20007",
            Some("agt_rev20003"),
            "done",
            "profile-hot-paths",
        ),
    ];
    s.agent = Some("agt_lead0001".to_owned());
    s.lines = vec![
        Line::User(
            "Review expressjs/cors with three reviewers and merge their findings.".to_owned(),
        ),
        Line::Assistant {
            text: "I'll clone the repo, then spawn three reviewers.".to_owned(),
            tools: vec!["bash".to_owned(), "bash".to_owned()],
            error: None,
        },
        Line::Tool {
            name: "bash".to_owned(),
            text: "Cloning into 'cors'... done.".to_owned(),
            is_error: false,
        },
    ];
    s.flow.place(&s.agents, [0.0, 0.0]);
    s.pending = vec![Pending {
        run_name: "lead-reviewer".to_owned(),
        agent: "agt_rev10002".to_owned(),
        agent_name: "security-review".to_owned(),
        request_id: "req_1".to_owned(),
        tool: "network".to_owned(),
        target: "registry.npmjs.org".to_owned(),
        title: None,
    }];
    s.activity = [
        "api-review ended",
        "perf-review paused",
        "security-review asked to reach registry.npmjs.org",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
}

/// The demo data, opened on the Approvals page with a second request waiting.
pub fn demo_approvals(s: &mut State) {
    demo(s);
    s.section = Section::Approvals;
    s.pending.push(Pending {
        run_name: "docs-writer".to_owned(),
        agent: "agt_lead0001".to_owned(),
        agent_name: "docs-writer".to_owned(),
        request_id: "req_2".to_owned(),
        tool: "bash".to_owned(),
        target: "git push origin review/cors".to_owned(),
        title: Some("Run git push origin review/cors".to_owned()),
    });
}

/// The wall clock in epoch milliseconds, as alineod stamps runs.
pub fn now_millis() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

/// "just now", "12 min ago", "3 h ago", "2 d ago".
pub fn ago(millis: f64) -> String {
    let min = ((now_millis() - millis) / 60_000.0).max(0.0) as u64;
    match min {
        0 => "just now".to_owned(),
        1..=59 => format!("{min} min ago"),
        60..=2879 => format!("{} h ago", min / 60),
        _ => format!("{} d ago", min / 1440),
    }
}

fn demo_specs() -> Vec<Spec> {
    ["lead-reviewer", "docs-writer", "bug-triage"]
        .iter()
        .map(|n| Spec {
            name: (*n).to_owned(),
            path: PathBuf::from(format!("/demo/{n}.json")),
        })
        .collect()
}

/// The new-run screen, empty.
pub fn demo_compose(s: &mut State) {
    demo(s);
    s.specs = demo_specs();
    s.composing = Some(Compose { sent: None });
    s.input = TextEdit::new("");
}

/// The new-run screen with the agent list open.
pub fn demo_compose_menu(s: &mut State) {
    demo_compose(s);
    s.spec_menu = true;
    s.input = TextEdit::new("Review expressjs/cors and list the three riskiest findings.");
}

/// The new-run screen just after Start.
pub fn demo_starting(s: &mut State) {
    demo_compose(s);
    s.composing = Some(Compose {
        sent: Some("Review expressjs/cors and list the three riskiest findings.".to_owned()),
    });
}

/// A run whose root has spawned nothing yet: the chat alone.
pub fn demo_solo(s: &mut State) {
    demo(s);
    s.agents.truncate(1);
    s.flow.reset();
    s.flow.place(&s.agents, [0.0, 0.0]);
    s.pending.clear();
}

/// A sub-agent selected, with its stats panel open.
pub fn demo_stats(s: &mut State) {
    demo(s);
    s.agent = Some("agt_rev10002".to_owned());
    s.stats_open = true;
    s.stats = Some(Stats {
        agent: "agt_rev10002".to_owned(),
        spec: "security-review".to_owned(),
        created: Some(now_millis() - 3.0 * 60_000.0),
        outcome: None,
        user_messages: 2,
        assistant_messages: 3,
        tool_calls: 14,
        tokens_in: 48_210,
        tokens_out: 6_940,
        tokens_total: 55_150,
        cost: 0.0231,
        context_percent: Some(21.4),
    });
}

/// The demo with a message held while the lead works.
pub fn demo_queued(s: &mut State) {
    demo(s);
    s.queued = Some(Queued {
        agent: "agt_lead0001".to_owned(),
        text: "Also check the README for stale examples.".to_owned(),
    });
}

/// The demo just after a send: the message shows before the transcript has it.
pub fn demo_sent(s: &mut State) {
    demo(s);
    let user_lines = s
        .lines
        .iter()
        .filter(|l| matches!(l, Line::User(_)))
        .count();
    s.echo = Some(Echo {
        agent: "agt_lead0001".to_owned(),
        text: "Now summarise the open risks.".to_owned(),
        user_lines,
        at: std::time::Instant::now(),
    });
}

/// The demo with the agent menu open on a paused agent.
pub fn demo_paused(s: &mut State) {
    demo(s);
    s.agent = Some("agt_rev20003".to_owned());
    s.menu = true;
}

/// `seconds` before now.
fn seconds_ago(seconds: u64) -> Instant {
    Instant::now()
        .checked_sub(Duration::from_secs(seconds))
        .unwrap_or_else(Instant::now)
}

/// The demo after alineod stopped answering 40 s ago. The last answer came 60 s ago.
pub fn demo_offline(s: &mut State) {
    demo(s);
    s.connection = Connection::default();
    s.connection.observe(Reach::Online, seconds_ago(60));
    s.connection.observe(
        Reach::Unreachable("cannot reach alineod: Connection refused".to_owned()),
        seconds_ago(40),
    );
}

/// The demo when alineod refuses the token.
pub fn demo_rejected(s: &mut State) {
    demo(s);
    s.connection.observe(
        Reach::Rejected("401 from http://127.0.0.1:4600/runs: unauthorized".to_owned()),
        Instant::now(),
    );
}

/// The demo when an event stream is closed and approvals may not arrive.
pub fn demo_degraded(s: &mut State) {
    demo(s);
    s.connection.stream_down("run_0a7f3c91");
}

/// The demo with the settings dialog open.
pub fn demo_settings(s: &mut State) {
    demo(s);
    s.specs = demo_specs();
    s.open_settings();
    s.form.detail = SpecView::from_json(DEMO_SPEC);
}

/// A spec like the ones `alineo add` saves.
pub const DEMO_SPEC: &str = r#"{
  "name": "lead-reviewer",
  "title": "Lead Reviewer",
  "description": "Reads a repository, spawns three reviewers and merges what they find.",
  "harness": "pi",
  "provider": "nvidia",
  "model": "nvidia/nemotron-3-super-120b-a12b",
  "packages": ["git", "node"],
  "env": {"NVIDIA_API_KEY": "${NVIDIA_API_KEY}"},
  "resources": {"cpu": "1000m", "memory": "2Gi"},
  "setup": [
    {"name": "Clone the repository",
     "run": "git clone --depth 1 https://github.com/expressjs/cors /workspace/cors"},
    {"name": "Install dependencies from the lockfile",
     "run": "npm ci --no-audit --no-fund --silent", "cwd": "/workspace/cors"}
  ]
}"#;

/// The settings dialog with the address changed and a failed test.
pub fn demo_settings_error(s: &mut State) {
    demo_settings(s);
    s.settings.minimap = false;
    s.form.url = TextEdit::new("http://10.0.0.7:4600");
    s.form.token = TextEdit::new("not-the-token").secure();
    s.form.outcome = Some(Outcome::NotApplied(Reach::Unreachable(
        "cannot reach alineod: Connection refused (os error 111)".to_owned(),
    )));
    s.form.busy = Busy::Idle;
}

/// The settings dialog with a spec open for editing and one change made.
pub fn demo_settings_edit(s: &mut State) {
    demo_settings(s);
    s.edit_spec();
    s.form.json = TextEdit::new(DEMO_SPEC.replace("Reads a repository", "Reads one repository"));
}

/// The same edit, with a comma missing.
pub fn demo_settings_edit_error(s: &mut State) {
    demo_settings(s);
    s.edit_spec();
    s.form.json = TextEdit::new(DEMO_SPEC.replace("\"harness\": \"pi\",", "\"harness\": \"pi\""));
}
