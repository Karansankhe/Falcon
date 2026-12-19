//! Talking to alineod. One worker thread owns every request the user makes and refreshes the
//! board every two seconds. One more thread per open run reads its event stream, which is where
//! approvals come from: alineod has no route that lists pending approvals yet.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::AppHandle;
use serde_json::{Value, json};

use crate::connection::Reach;
use crate::model::{Agent, Decision, Line, Pending, Run, State, Stats};

/// What the view asks the worker to do.
pub enum Command {
    SelectRun(Option<String>),
    SelectAgent(Option<String>),
    /// Whether the stats panel is open, and so whether a refresh fetches the agent's stats.
    Stats(bool),
    /// Starts a run from the spec in this file, with `prompt` as the root agent's first turn.
    StartRun {
        spec: PathBuf,
        prompt: String,
    },
    /// A new message, answered in a turn of its own.
    Prompt {
        agent: String,
        text: String,
    },
    /// A message put into the reply the agent is writing now.
    Interrupt {
        agent: String,
        text: String,
    },
    Pause(String),
    Resume(String),
    /// Ends the agent and releases its sandbox: alineod's stop.
    End(String),
    Answer {
        agent: String,
        request_id: String,
        decision: Decision,
    },
    /// Polls at once and opens every event stream again, instead of waiting for the back-off.
    Retry,
    /// Checks an address and token and reports the result to the settings dialog.
    Test {
        base: String,
        token: Option<String>,
    },
    /// Checks an address and token. If they work, the worker uses them from now on.
    Apply {
        base: String,
        token: Option<String>,
    },
}

#[derive(Clone)]
pub struct Client {
    pub base: String,
    token: Option<String>,
    agent: ureq::Agent,
}

impl Client {
    pub fn new(base: String, token: Option<String>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .build();
        Client {
            base: base.trim_end_matches('/').to_owned(),
            token,
            agent,
        }
    }

    fn request(&self, method: &str, path: &str) -> ureq::Request {
        let r = self
            .agent
            .request(method, &format!("{}{}", self.base, path));
        match &self.token {
            Some(t) => r.set("Authorization", &format!("Bearer {t}")),
            None => r,
        }
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        self.get_checked(path, Duration::from_secs(10))
            .map_err(|fault| fault.text)
    }

    /// Like `get`, but the error keeps the HTTP status, so the caller can tell a refused
    /// token from a daemon that is not there.
    fn get_checked(&self, path: &str, timeout: Duration) -> Result<Value, Fault> {
        let response = self
            .request("GET", path)
            .timeout(timeout)
            .call()
            .map_err(fault_of)?;
        response.into_json().map_err(|e| Fault {
            status: None,
            text: format!("GET {path}: {e}"),
        })
    }

    fn post(&self, path: &str, body: Value) -> Result<Value, String> {
        self.request("POST", path)
            .timeout(Duration::from_secs(30))
            .send_json(body)
            .map_err(|e| fault_of(e).text)?
            .into_json()
            .map_err(|e| format!("POST {path}: {e}"))
    }

    fn send(&self, method: &str, path: &str, body: Value) -> Result<(), String> {
        self.request(method, path)
            .timeout(Duration::from_secs(30))
            .send_json(body)
            .map_err(|e| fault_of(e).text)?;
        Ok(())
    }
}

/// Why a request failed: the HTTP status, if alineod answered, and a line for the user.
struct Fault {
    status: Option<u16>,
    text: String,
}

fn fault_of(e: ureq::Error) -> Fault {
    match e {
        ureq::Error::Status(code, resp) => {
            let url = resp.get_url().to_owned();
            let body = resp.into_string().unwrap_or_default();
            Fault {
                status: Some(code),
                text: format!(
                    "{code} from {url}: {}",
                    body.chars().take(200).collect::<String>()
                ),
            }
        }
        ureq::Error::Transport(t) => Fault {
            status: None,
            text: format!("cannot reach alineod: {t}"),
        },
    }
}

/// What a failed request says about the connection.
fn reach_of(fault: Fault) -> Reach {
    match fault.status {
        Some(401 | 403) => Reach::Rejected(fault.text),
        _ => Reach::Unreachable(fault.text),
    }
}

/// How long a check of an address may take.
const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

/// Asks alineod if it is there (`/health`, which needs no token) and then if it accepts the
/// token (`/runs`).
fn probe(client: &Client) -> Reach {
    if let Err(fault) = client.get_checked("/health", PROBE_TIMEOUT) {
        return Reach::Unreachable(fault.text);
    }
    match client.get_checked("/runs?limit=1", PROBE_TIMEOUT) {
        Ok(_) => Reach::Online,
        Err(fault) => reach_of(fault),
    }
}

/// A string field of a JSON object, or empty when it is missing or not a string.
fn str_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// A string field of a JSON object, if it is there.
fn opt_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn runs(v: &Value) -> Vec<Run> {
    let list = v
        .get("runs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    list.iter()
        .map(|r| Run {
            id: str_field(r, "runId"),
            open: str_field(r, "state") == "open",
            name: str_field(r, "rootAgentId"),
            created: r.get("createdAt").and_then(Value::as_f64),
        })
        .collect()
}

/// Agent id to spec name. Shared by the worker and the event readers, so names stay put while
/// the user moves between runs.
#[derive(Clone, Default)]
pub struct Names(Arc<Mutex<HashMap<String, String>>>);

impl Names {
    fn get(&self, id: &str) -> Option<String> {
        let map = self
            .0
            .lock()
            .expect("no thread panics while holding the names lock");
        map.get(id).cloned()
    }
    fn put(&self, id: String, name: String) {
        let mut map = self
            .0
            .lock()
            .expect("no thread panics while holding the names lock");
        map.insert(id, name);
    }
    /// The spec name, asking alineod once when it is not known yet.
    fn lookup(&self, client: &Client, id: &str) -> String {
        if id.is_empty() {
            return "an agent".to_owned();
        }
        if let Some(n) = self.get(id) {
            return n;
        }
        let name = client
            .get(&format!("/agents/{id}"))
            .ok()
            .map(|v| str_field(&v, "specName"))
            .filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| "agent".to_owned());
        self.put(id.to_owned(), name.clone());
        name
    }
}

/// "#2", "#3" on agents whose spec name a sibling already has.
fn number_twins(agents: &mut [Agent]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for a in agents.iter_mut() {
        let base = if a.spec.is_empty() {
            "agent".to_owned()
        } else {
            a.spec.clone()
        };
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        a.name = if *n == 1 {
            base
        } else {
            format!("{base} #{n}")
        };
    }
}

fn agents(v: &Value) -> Vec<Agent> {
    let list = v
        .get("agents")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out: Vec<Agent> = list
        .iter()
        .map(|a| Agent {
            id: str_field(a, "agentId"),
            parent: opt_field(a, "parentAgentId"),
            state: str_field(a, "state"),
            spec: str_field(a, "specName"),
            name: String::new(),
        })
        .collect();
    tree_order(&mut out);
    number_twins(&mut out);
    out
}

/// Parents before their children, so the list reads as a tree when indented by depth.
fn tree_order(agents: &mut Vec<Agent>) {
    let mut ordered = Vec::with_capacity(agents.len());
    let mut seen = HashSet::new();
    fn visit(id: Option<&str>, all: &[Agent], seen: &mut HashSet<String>, out: &mut Vec<Agent>) {
        for a in all.iter().filter(|a| a.parent.as_deref() == id) {
            if seen.insert(a.id.clone()) {
                out.push(a.clone());
                visit(Some(&a.id), all, seen, out);
            }
        }
    }
    visit(None, agents, &mut seen, &mut ordered);
    // Anything whose parent is not in the list still shows, at the end.
    ordered.extend(agents.iter().filter(|a| !seen.contains(&a.id)).cloned());
    *agents = ordered;
}

fn transcript(v: &Value) -> Vec<Line> {
    let mut out = Vec::new();
    for turn in v
        .get("turns")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for m in turn
            .get("messages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match m.get("role").and_then(Value::as_str) {
                Some("user") => out.push(Line::User(str_field(m, "text"))),
                Some("assistant") => out.push(Line::Assistant {
                    text: str_field(m, "text"),
                    tools: m
                        .get("toolCalls")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(|c| str_field(c, "name"))
                        .collect(),
                    error: opt_field(m, "errorMessage"),
                }),
                Some("tool") => out.push(Line::Tool {
                    name: str_field(m, "toolName"),
                    text: str_field(m, "text"),
                    is_error: m.get("isError").and_then(Value::as_bool).unwrap_or(false),
                }),
                _ => {}
            }
        }
    }
    out
}

/// What every reader of alineod needs: the client, the way into the UI, and the name cache.
#[derive(Clone)]
struct Link {
    client: Client,
    ui: AppHandle<State>,
    names: Names,
    /// Counts the daemons the board has used. An event reader of an older daemon stops when
    /// this moves on.
    epoch: Arc<AtomicU64>,
}

impl Link {
    fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Relaxed)
    }
}

/// An event stream that has ended.
struct Ended {
    run: String,
    /// The stream opened before it ended. A stream that never opened is a failure to retry
    /// more slowly.
    opened: bool,
}

/// When a run's event stream may be opened again.
struct Retry {
    failures: u32,
    not_before: Instant,
}

/// The wait before a stream that failed `failures` times in a row opens again: 1 s, 2 s, 4 s
/// and so on, at most 30 s.
fn backoff(failures: u32) -> Duration {
    Duration::from_secs((1_u64 << failures.min(5)).min(30))
}

/// Which runs have an event reader, and when a reader that ended may start again.
#[derive(Default)]
struct Watchers {
    live: HashSet<String>,
    ended: Arc<Mutex<Vec<Ended>>>,
    retry: HashMap<String, Retry>,
}

impl Watchers {
    /// Takes in the readers that ended since the last call.
    fn sweep(&mut self, now: Instant) {
        let ended = std::mem::take(
            &mut *self
                .ended
                .lock()
                .expect("no thread panics while holding the ended lock"),
        );
        for Ended { run, opened } in ended {
            self.live.remove(&run);
            let failures = if opened {
                0
            } else {
                self.retry.get(&run).map_or(0, |r| r.failures) + 1
            };
            let not_before = now + backoff(failures);
            self.retry.insert(
                run,
                Retry {
                    failures,
                    not_before,
                },
            );
        }
    }

    /// A run that is open needs a reader when it has none and its wait is over.
    fn should_start(&self, run: &str, now: Instant) -> bool {
        !self.live.contains(run) && self.retry.get(run).is_none_or(|r| now >= r.not_before)
    }

    /// Ends every wait: the user asked to try again.
    fn retry_now(&mut self) {
        self.retry.clear();
    }

    /// Forgets every reader: the board moved to another daemon.
    fn forget_all(&mut self) {
        self.live.clear();
        self.retry.clear();
    }
}

/// What the user is looking at, which decides what a refresh fetches.
#[derive(Default)]
struct Focus {
    run: Option<String>,
    agent: Option<String>,
    /// The stats panel is open, so each refresh also reads the agent's stats.
    stats: bool,
}

/// The worker: runs commands, then refreshes what the board shows.
pub fn work(client: Client, commands: Receiver<Command>, ui: AppHandle<State>) {
    let mut link = Link {
        client,
        ui,
        names: Names::default(),
        epoch: Arc::new(AtomicU64::new(0)),
    };
    let mut focus = Focus::default();
    let mut watchers = Watchers::default();
    loop {
        let note: Option<String> = match commands.recv_timeout(Duration::from_secs(2)) {
            Ok(Command::StartRun { spec, prompt }) => {
                start_run(&link, &mut focus, &spec, prompt);
                None
            }
            Ok(Command::Retry) => {
                watchers.retry_now();
                None
            }
            Ok(Command::Test { base, token }) => {
                let reach = probe(&Client::new(base, token));
                link.ui
                    .update(move |state, _| state.form.finish_test(reach));
                None
            }
            Ok(Command::Apply { base, token }) => {
                let candidate = Client::new(base.clone(), token.clone());
                let reach = probe(&candidate);
                if reach == Reach::Online {
                    link.client = candidate;
                    link.names = Names::default();
                    link.epoch.fetch_add(1, Ordering::Relaxed);
                    watchers.forget_all();
                    focus = Focus::default();
                    link.ui
                        .update(move |state, _| state.use_endpoint(base, token));
                } else {
                    link.ui
                        .update(move |state, _| state.form.finish_test(reach));
                }
                None
            }
            Ok(command) => run_command(&link.client, &mut focus, command),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        refresh(&link, &focus, &mut watchers, note);
    }
}

/// Runs one command. Returns the line for the status bar, if the command went to alineod.
/// The note a command leaves when alineod accepted it.
const SENT: &str = "Sent.";

fn run_command(client: &Client, focus: &mut Focus, command: Command) -> Option<String> {
    let result = match command {
        Command::SelectRun(run) => {
            focus.run = run;
            focus.agent = None;
            return None;
        }
        Command::SelectAgent(agent) => {
            focus.agent = agent;
            return None;
        }
        Command::Stats(open) => {
            focus.stats = open;
            return None;
        }
        Command::StartRun { .. }
        | Command::Retry
        | Command::Test { .. }
        | Command::Apply { .. } => return None,
        Command::Prompt { agent, text } => client.send(
            "POST",
            &format!("/agents/{agent}/prompt"),
            json!({ "text": text }),
        ),
        Command::Interrupt { agent, text } => client.send(
            "POST",
            &format!("/agents/{agent}/steer"),
            json!({ "message": text }),
        ),
        Command::Pause(agent) => client.send("POST", &format!("/agents/{agent}/pause"), json!({})),
        Command::Resume(agent) => {
            client.send("POST", &format!("/agents/{agent}/resume"), json!({}))
        }
        Command::End(agent) => client.send("POST", &format!("/agents/{agent}/stop"), json!({})),
        Command::Answer {
            agent,
            request_id,
            decision,
        } => client.send(
            "POST",
            &format!("/agents/{agent}/permission"),
            json!({ "requestId": request_id, "decision": { "kind": decision.wire_name() } }),
        ),
    };
    Some(match result {
        Ok(()) => SENT.to_owned(),
        Err(error) => error,
    })
}

/// Reads the spec file and asks alineod for a run. Returns the run id and the root agent's id.
fn create_run(
    client: &Client,
    spec: &std::path::Path,
    prompt: &str,
) -> Result<(String, String), String> {
    let text = std::fs::read_to_string(spec)
        .map_err(|e| format!("cannot read {}: {e}", spec.display()))?;
    let spec: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} is not valid JSON: {e}", spec.display()))?;
    let reply = client.post("/runs", json!({ "spec": spec, "prompt": prompt }))?;
    let run = str_field(&reply, "runId");
    let agent = str_field(&reply, "rootAgentId");
    if run.is_empty() || agent.is_empty() {
        return Err("alineod's reply named no run".to_owned());
    }
    Ok((run, agent))
}

/// Starts a run and points the board at it. A failure gives the prompt back to the new-run
/// screen.
fn start_run(link: &Link, focus: &mut Focus, spec: &std::path::Path, prompt: String) {
    match create_run(&link.client, spec, &prompt) {
        Ok((run, agent)) => {
            focus.run = Some(run.clone());
            focus.agent = Some(agent.clone());
            link.ui
                .update(move |state, _| state.run_started(run, agent, &prompt));
        }
        Err(error) => link
            .ui
            .update(move |state, _| state.run_failed(prompt, error)),
    }
}

/// An agent's stats from `GET /agents/{id}`.
fn stats(value: &Value) -> Stats {
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_u64).unwrap_or(0);
    let session = value.get("sessionStats").cloned().unwrap_or(Value::Null);
    let tokens = session.get("tokens").cloned().unwrap_or(Value::Null);
    Stats {
        agent: str_field(value, "agentId"),
        spec: str_field(value, "specName"),
        created: value.get("createdAt").and_then(Value::as_f64),
        outcome: opt_field(value, "outcome"),
        user_messages: number(&session, "userMessages"),
        assistant_messages: number(&session, "assistantMessages"),
        tool_calls: number(&session, "toolCalls"),
        tokens_in: number(&tokens, "input"),
        tokens_out: number(&tokens, "output"),
        tokens_total: number(&tokens, "total"),
        cost: session.get("cost").and_then(Value::as_f64).unwrap_or(0.0),
        context_percent: session
            .get("contextUsage")
            .and_then(|c| c.get("percent"))
            .and_then(Value::as_f64),
    }
}

fn refresh(link: &Link, focus: &Focus, watchers: &mut Watchers, note: Option<String>) {
    let mut list: Vec<Run> = match link
        .client
        .get_checked("/runs?limit=50", Duration::from_secs(10))
    {
        Ok(value) => runs(&value),
        Err(fault) => {
            let reach = reach_of(fault);
            link.ui
                .update(move |state, _| state.connection.observe(reach, Instant::now()));
            return;
        }
    };
    watchers.sweep(Instant::now());
    // `name` holds the root agent id until it is swapped for that agent's spec name.
    for run in &mut list {
        run.name = link.names.lookup(&link.client, &run.name);
    }
    for run in &list {
        if run.open && watchers.should_start(&run.id, Instant::now()) {
            watchers.live.insert(run.id.clone());
            spawn_watch(link, &watchers.ended, &run.id, &run.name);
        }
    }
    let open_runs: HashSet<String> = list
        .iter()
        .filter(|run| run.open)
        .map(|run| run.id.clone())
        .collect();
    let tree: Option<Result<Vec<Agent>, String>> = focus.run.as_ref().map(|run| {
        link.client
            .get(&format!("/runs/{run}"))
            .map(|value| agents(&value))
    });
    if let Some(Ok(tree)) = &tree {
        for agent in tree {
            link.names.put(agent.id.clone(), agent.name.clone());
        }
    }
    let lines: Option<Result<Vec<Line>, String>> = focus.agent.as_ref().map(|agent| {
        link.client
            .get(&format!("/agents/{agent}/transcript"))
            .map(|value| transcript(&value))
    });
    let agent_stats: Option<Stats> = focus
        .agent
        .as_ref()
        .filter(|_| focus.stats)
        .and_then(|agent| link.client.get(&format!("/agents/{agent}")).ok())
        .map(|value| stats(&value));
    link.ui.update(move |state, _| {
        state.connection.observe(Reach::Online, Instant::now());
        state.connection.keep_open_runs(&open_runs);
        if state.stats_open {
            state.stats = agent_stats;
        }
        state.runs = list;
        match tree {
            Some(Ok(tree)) => {
                state.agents = tree;
                let canvas = state.canvas;
                state.flow.place(&state.agents, canvas);
                state.flush_queue();
            }
            Some(Err(error)) => state.status = error,
            None => state.agents.clear(),
        }
        match lines {
            Some(Ok(lines)) => state.lines = lines,
            Some(Err(error)) => state.status = error,
            None => state.lines.clear(),
        }
        state.settle_echo();
        state.pick_defaults();
        if let Some(note) = note {
            // A failed send never reaches the transcript, so its echo must not linger.
            if note != SENT {
                state.echo = None;
            }
            state.status = note;
        }
    });
}

/// Reads one run's event stream for as long as alineod keeps it open. It starts from the first
/// event, so approvals asked before the board opened are found too.
fn spawn_watch(link: &Link, ended: &Arc<Mutex<Vec<Ended>>>, run: &str, run_name: &str) {
    let (link, ended) = (link.clone(), Arc::clone(ended));
    let (run, name) = (run.to_owned(), run_name.to_owned());
    let epoch = link.epoch();
    std::thread::spawn(move || {
        let opened = watch(&link, &run, &name, epoch);
        if link.epoch() == epoch {
            let closed = run.clone();
            link.ui
                .update(move |state, _| state.connection.stream_down(&closed));
        }
        ended
            .lock()
            .expect("no thread panics while holding the ended lock")
            .push(Ended { run, opened });
    });
}

/// Reads one event stream until it ends. Returns whether it opened. `epoch` is the daemon the
/// stream belongs to: when the board moves to another daemon, the reader stops.
fn watch(link: &Link, run: &str, run_name: &str, epoch: u64) -> bool {
    let response = match link
        .client
        .request("GET", &format!("/runs/{run}/events"))
        .call()
    {
        Ok(response) => response,
        // The connection state tells the user: the stream shows as closed until it opens.
        Err(_) => return false,
    };
    {
        let run = run.to_owned();
        link.ui
            .update(move |state, _| state.connection.stream_up(&run));
    }
    let mut event = String::new();
    let mut data = String::new();
    for line in BufReader::new(response.into_reader()).lines() {
        if link.epoch() != epoch {
            break;
        }
        let Ok(line) = line else { break };
        if let Some(rest) = line.strip_prefix("event: ") {
            event = rest.to_owned();
        } else if let Some(rest) = line.strip_prefix("data: ") {
            data = rest.to_owned();
        } else if line.is_empty() && !event.is_empty() {
            let payload: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
            on_event(link, run_name, &event, &payload);
            event.clear();
            data.clear();
        }
    }
    true
}

/// The events worth a line in Activity, as a phrase after the agent's name. Turn, session,
/// message and state-change events fire on every turn and only bury these, so they get none.
fn phrase(event: &str, data: &Value) -> Option<String> {
    let phrase = match event {
        "agent.spawned" => "started".to_owned(),
        "agent.paused" => "paused".to_owned(),
        "agent.resumed" => "resumed".to_owned(),
        "agent.ended" => match str_field(data, "outcome").as_str() {
            "" | "success" => "finished".to_owned(),
            outcome => format!("ended: {outcome}"),
        },
        "tool.started" => format!("used {}", str_field(data, "toolName")),
        "permission.resolved" => {
            let decision = data
                .get("decision")
                .map(|d| str_field(d, "kind"))
                .unwrap_or_default();
            match decision.as_str() {
                "reject" => "was denied".to_owned(),
                "always" => "was always allowed".to_owned(),
                _ => "was allowed".to_owned(),
            }
        }
        _ => return None,
    };
    Some(phrase)
}

fn on_event(link: &Link, run_name: &str, event: &str, data: &Value) {
    let agent = str_field(data, "agentId");
    let line: Option<String> = phrase(event, data)
        .map(|what| format!("{} {what}", link.names.lookup(&link.client, &agent)));
    match event {
        "permission.requested" => {
            let pending = Pending {
                run_name: run_name.to_owned(),
                agent_name: link.names.lookup(&link.client, &agent),
                agent,
                request_id: str_field(data, "requestId"),
                tool: str_field(data, "tool"),
                target: str_field(data, "target"),
                title: opt_field(data, "title"),
            };
            link.ui.update(move |state, _| {
                if !state
                    .pending
                    .iter()
                    .any(|p| p.request_id == pending.request_id)
                {
                    state.pending.push(pending);
                }
            });
        }
        "permission.resolved" => {
            let id = str_field(data, "requestId");
            link.ui.update(move |state, _| {
                state.pending.retain(|p| p.request_id != id);
                if let Some(line) = line {
                    state.log(line);
                }
            });
        }
        _ => {
            if let Some(line) = line {
                link.ui.update(move |state, _| state.log(line));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Answers the next request on `listener` with `status` and `body`. Returns what the
    /// client asked.
    fn answer(listener: &TcpListener, status: &str, body: &str) -> String {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut seen = Vec::new();
        let mut chunk = [0_u8; 4096];
        loop {
            let n = stream.read(&mut chunk).expect("read");
            seen.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&seen).into_owned();
            if let Some(split) = text.find("\r\n\r\n") {
                let length = text
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                if seen.len() >= split + 4 + length {
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(reply.as_bytes()).expect("write");
        String::from_utf8_lossy(&seen).into_owned()
    }

    /// A one-request stand-in for alineod: answers with `status` and `body`, and sends back
    /// what the client asked.
    fn serve_once(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let (status, body) = (status.to_owned(), body.to_owned());
        let handle = std::thread::spawn(move || answer(&listener, &status, &body));
        (base, handle)
    }

    /// A stand-in that answers one request after another with the given replies.
    fn serve_in_turn(replies: &[(&str, &str)]) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let replies: Vec<(String, String)> = replies
            .iter()
            .map(|(status, body)| ((*status).to_owned(), (*body).to_owned()))
            .collect();
        let handle = std::thread::spawn(move || {
            replies
                .iter()
                .map(|(status, body)| answer(&listener, status, body))
                .collect()
        });
        (base, handle)
    }

    fn spec_file(name: &str, text: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("falcon-board-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join(name);
        std::fs::write(&path, text).expect("write");
        path
    }

    #[test]
    fn create_run_posts_the_spec_and_prompt_and_reads_the_ids() {
        let spec = spec_file("ok.json", r#"{"name":"lead","harness":"pi"}"#);
        let (base, server) = serve_once("202 Accepted", r#"{"runId":"r_1","rootAgentId":"a_1"}"#);
        let client = Client::new(base, None);
        let ids = create_run(&client, &spec, "hello").expect("run");
        assert_eq!(ids, ("r_1".to_owned(), "a_1".to_owned()));
        let request = server.join().expect("server");
        assert!(request.starts_with("POST /runs "), "{request}");
        assert!(request.contains(r#""prompt":"hello""#), "{request}");
        assert!(request.contains(r#""name":"lead""#), "{request}");
    }

    #[test]
    fn create_run_reports_a_refusal_and_a_missing_or_broken_spec() {
        let spec = spec_file("refused.json", "{}");
        let (base, server) = serve_once("429 Too Many Requests", r#"{"error":"limit"}"#);
        let error = create_run(&Client::new(base, None), &spec, "x").expect_err("refused");
        assert!(error.contains("429"), "{error}");
        server.join().expect("server");

        let client = Client::new("http://127.0.0.1:1".to_owned(), None);
        let missing = create_run(&client, std::path::Path::new("/no/such/spec.json"), "x");
        assert!(missing.expect_err("missing").contains("cannot read"));
        let broken = spec_file("broken.json", "{not json");
        assert!(
            create_run(&client, &broken, "x")
                .expect_err("broken")
                .contains("not valid JSON")
        );
    }
    #[test]
    fn probe_finds_a_daemon_that_accepts_the_token() {
        let (base, server) =
            serve_in_turn(&[("200 OK", r#"{"ok":true}"#), ("200 OK", r#"{"runs":[]}"#)]);
        let client = Client::new(base, Some("secret".to_owned()));
        assert_eq!(probe(&client), Reach::Online);
        let seen = server.join().expect("server");
        assert!(seen[0].starts_with("GET /health "), "{}", seen[0]);
        assert!(seen[1].starts_with("GET /runs"), "{}", seen[1]);
        assert!(seen[1].contains("Bearer secret"), "{}", seen[1]);
    }

    #[test]
    fn probe_tells_a_refused_token_from_a_daemon_that_is_not_there() {
        let (base, server) = serve_in_turn(&[
            ("200 OK", r#"{"ok":true}"#),
            ("401 Unauthorized", r#"{"error":"unauthorized"}"#),
        ]);
        let reach = probe(&Client::new(base, None));
        assert!(matches!(reach, Reach::Rejected(_)), "{reach:?}");
        server.join().expect("server");

        let gone = probe(&Client::new("http://127.0.0.1:1".to_owned(), None));
        assert!(matches!(gone, Reach::Unreachable(_)), "{gone:?}");
    }

    #[test]
    fn a_server_error_is_not_a_refused_token() {
        let (base, server) = serve_in_turn(&[
            ("200 OK", r#"{"ok":true}"#),
            ("500 Internal Server Error", r#"{"error":"boom"}"#),
        ]);
        let reach = probe(&Client::new(base, None));
        assert!(matches!(reach, Reach::Unreachable(_)), "{reach:?}");
        server.join().expect("server");
    }

    #[test]
    fn the_wait_before_a_stream_opens_again_doubles_up_to_30_seconds() {
        let waits: Vec<u64> = (0..8).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30, 30]);
    }

    fn end(watchers: &Watchers, run: &str, opened: bool) {
        watchers.ended.lock().expect("lock").push(Ended {
            run: run.to_owned(),
            opened,
        });
    }

    #[test]
    fn a_stream_that_ended_opens_again_after_its_wait() {
        let t0 = Instant::now();
        let mut watchers = Watchers::default();
        assert!(watchers.should_start("run_1", t0));
        watchers.live.insert("run_1".to_owned());
        assert!(!watchers.should_start("run_1", t0), "one reader per run");

        end(&watchers, "run_1", true);
        watchers.sweep(t0);
        assert!(!watchers.should_start("run_1", t0));
        assert!(watchers.should_start("run_1", t0 + Duration::from_secs(1)));
    }

    #[test]
    fn a_stream_that_keeps_failing_waits_longer_each_time() {
        let t0 = Instant::now();
        let mut watchers = Watchers::default();
        for _ in 0..3 {
            end(&watchers, "run_1", false);
            watchers.sweep(t0);
        }
        assert!(!watchers.should_start("run_1", t0 + Duration::from_secs(7)));
        assert!(watchers.should_start("run_1", t0 + Duration::from_secs(8)));
        end(&watchers, "run_1", true);
        watchers.sweep(t0);
        assert!(watchers.should_start("run_1", t0 + Duration::from_secs(1)));
    }

    #[test]
    fn retry_now_ends_every_wait() {
        let t0 = Instant::now();
        let mut watchers = Watchers::default();
        end(&watchers, "run_1", false);
        watchers.sweep(t0);
        assert!(!watchers.should_start("run_1", t0));
        watchers.retry_now();
        assert!(watchers.should_start("run_1", t0));
    }
}
