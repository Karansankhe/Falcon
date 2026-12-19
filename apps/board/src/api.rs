//! Talking to alineod. One worker thread owns every request the user makes and refreshes the
//! board every two seconds. One more thread per open run reads its event stream, which is where
//! approvals come from: alineod has no route that lists pending approvals yet.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::AppHandle;
use serde_json::{Value, json};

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
        let response = self
            .request("GET", path)
            .timeout(Duration::from_secs(10))
            .call()
            .map_err(describe)?;
        response.into_json().map_err(|e| format!("GET {path}: {e}"))
    }

    fn post(&self, path: &str, body: Value) -> Result<Value, String> {
        self.request("POST", path)
            .timeout(Duration::from_secs(30))
            .send_json(body)
            .map_err(describe)?
            .into_json()
            .map_err(|e| format!("POST {path}: {e}"))
    }

    fn send(&self, method: &str, path: &str, body: Value) -> Result<(), String> {
        self.request(method, path)
            .timeout(Duration::from_secs(30))
            .send_json(body)
            .map_err(describe)?;
        Ok(())
    }
}

fn describe(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, resp) => {
            let url = resp.get_url().to_owned();
            let body = resp.into_string().unwrap_or_default();
            format!(
                "{code} from {url}: {}",
                body.chars().take(200).collect::<String>()
            )
        }
        ureq::Error::Transport(t) => format!("cannot reach alineod: {t}"),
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
    let link = Link {
        client,
        ui,
        names: Names::default(),
    };
    let mut focus = Focus::default();
    let mut streams: HashSet<String> = HashSet::new();
    loop {
        let note: Option<String> = match commands.recv_timeout(Duration::from_secs(2)) {
            Ok(Command::StartRun { spec, prompt }) => {
                start_run(&link, &mut focus, &spec, prompt);
                None
            }
            Ok(command) => run_command(&link.client, &mut focus, command),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        refresh(&link, &focus, &mut streams, note);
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
        Command::StartRun { .. } => return None,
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

fn refresh(link: &Link, focus: &Focus, streams: &mut HashSet<String>, note: Option<String>) {
    let mut list: Vec<Run> = match link.client.get("/runs?limit=50") {
        Ok(value) => runs(&value),
        Err(error) => {
            link.ui.update(move |state, _| {
                state.online = false;
                state.status = error;
            });
            return;
        }
    };
    // `name` holds the root agent id until it is swapped for that agent's spec name.
    for run in &mut list {
        run.name = link.names.lookup(&link.client, &run.name);
    }
    for run in &list {
        if run.open && streams.insert(run.id.clone()) {
            let (link, id, name) = (link.clone(), run.id.clone(), run.name.clone());
            std::thread::spawn(move || watch(&link, &id, &name));
        }
    }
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
        state.online = true;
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
fn watch(link: &Link, run: &str, run_name: &str) {
    let response = match link
        .client
        .request("GET", &format!("/runs/{run}/events"))
        .call()
    {
        Ok(response) => response,
        Err(error) => {
            let error = describe(error);
            link.ui.update(move |state, _| state.status = error);
            return;
        }
    };
    let mut event = String::new();
    let mut data = String::new();
    for line in BufReader::new(response.into_reader()).lines() {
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

    /// A one-request stand-in for alineod: answers with `status` and `body`, and sends back
    /// what the client asked.
    fn serve_once(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let (status, body) = (status.to_owned(), body.to_owned());
        let handle = std::thread::spawn(move || {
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
}
