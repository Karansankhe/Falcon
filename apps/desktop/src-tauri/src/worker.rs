//! One thread owns the executor, so only one task or action runs at a time.
//! UI Automation objects stay on that thread.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use falcon_agent::memory::{History, save};
use falcon_agent::tools::{ToolConfig, Tools};
use falcon_agent::{Agent, Event, Outcome, Provider};
use falcon_core::audit::{Audit, Entry};
use falcon_core::{AppRule, Executor, Policy, StopSignal};
use falcon_protocol::Action;
use falcon_windows::{InputMonitor, WindowsDesktop, credentials};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

/// How many audit entries the UI shows.
const SHOWN: usize = 50;
const MAX_STEPS: usize = 40;

/// Saved between runs. Consents are deliberately not: they are given each time.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub model: String,
    pub rules: HashMap<String, AppRule>,
    pub keep_days: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            model: "gemini:gemini-2.5-flash".into(),
            rules: HashMap::new(),
            keep_days: 30,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub control_enabled: bool,
    pub capture_consent: bool,
    pub stopped: bool,
    pub paused: bool,
    pub running: bool,
    pub settings: Settings,
    pub log: Vec<Entry>,
}

#[derive(Clone, Serialize)]
struct Approval {
    id: u64,
    reason: String,
}

enum Job {
    Action(Action, Sender<Result<(), String>>),
    Task(String, Receiver<String>),
}

type Pending = Arc<Mutex<Option<(u64, Sender<bool>)>>>;

#[derive(Clone)]
struct Shared {
    state: Arc<Mutex<Status>>,
    pending: Pending,
    paused: Arc<AtomicBool>,
    folder: PathBuf,
}

pub struct Host {
    app: AppHandle,
    jobs: Sender<Job>,
    shared: Shared,
    steering: Mutex<Option<Sender<String>>>,
    signal: StopSignal,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A saved key, else the environment variable.
pub fn lookup(name: &str) -> Option<String> {
    credentials::load(name).or_else(|| std::env::var(name).ok().filter(|v| !v.is_empty()))
}

impl Host {
    pub fn start(app: AppHandle, folder: PathBuf) -> Result<Host, String> {
        let settings = std::fs::read_to_string(folder.join("settings.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let signal = StopSignal::default();
        let shared = Shared {
            state: Arc::new(Mutex::new(Status {
                settings,
                ..Default::default()
            })),
            pending: Pending::default(),
            paused: Arc::default(),
            folder,
        };
        let (jobs, queue) = channel::<Job>();
        let (ready, started) = channel::<Result<(), String>>();
        let (worker_signal, worker) = (signal.clone(), shared.clone());
        let handle = app.clone();
        std::thread::spawn(move || {
            let desktop =
                InputMonitor::install(worker_signal.clone()).and_then(WindowsDesktop::new);
            let desktop = match desktop {
                Ok(desktop) => desktop,
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return;
                }
            };
            let _ = ready.send(Ok(()));
            let audit = Audit::to_file(worker.folder.join("audit.jsonl"));
            let executor = Executor::new(desktop, Policy::default(), worker_signal, audit);
            serve(executor, queue, app, worker);
        });
        started
            .recv()
            .map_err(|_| "the action worker did not start")??;
        Ok(Host {
            app: handle,
            jobs,
            shared,
            steering: Mutex::default(),
            signal,
        })
    }

    pub fn status(&self) -> Status {
        let mut status = lock(&self.shared.state).clone();
        status.stopped = self.signal.is_stopped();
        status.paused = self.shared.paused.load(Ordering::SeqCst);
        status
    }

    pub fn update(&self, change: impl FnOnce(&mut Status)) {
        change(&mut lock(&self.shared.state));
    }

    pub fn save_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut state = lock(&self.shared.state);
        change(&mut state.settings);
        let text = serde_json::to_string_pretty(&state.settings).map_err(|e| e.to_string())?;
        save(&self.shared.folder.join("settings.json"), &text).map_err(|e| e.to_string())
    }

    pub fn folder(&self) -> &PathBuf {
        &self.shared.folder
    }

    pub fn submit(&self, action: Action) -> Result<Receiver<Result<(), String>>, String> {
        let (reply, result) = channel();
        self.jobs
            .send(Job::Action(action, reply))
            .map_err(|_| "the action worker stopped")?;
        Ok(result)
    }

    /// Start a task, or redirect the one that is running.
    pub fn say(&self, text: String) -> Result<(), String> {
        let mut state = lock(&self.shared.state);
        let mut steering = lock(&self.steering);
        if state.running
            && let Some(sender) = steering.as_ref()
            && sender.send(text.clone()).is_ok()
        {
            return Ok(());
        }
        if !state.control_enabled {
            return Err("turn on computer control first".into());
        }
        let (sender, messages) = channel();
        self.signal.reset();
        self.shared.paused.store(false, Ordering::SeqCst);
        state.running = true;
        *steering = Some(sender);
        // Sent before the job, so it is the first entry of the new timeline.
        let started = Event {
            kind: "task",
            text: text.clone(),
        };
        let _ = self.app.emit("agent", started);
        self.jobs
            .send(Job::Task(text, messages))
            .map_err(|_| "the action worker stopped".into())
    }

    pub fn answer(&self, id: u64, approved: bool) {
        let mut pending = lock(&self.shared.pending);
        if pending.as_ref().is_some_and(|(waiting, _)| *waiting == id)
            && let Some((_, sender)) = pending.take()
        {
            let _ = sender.send(approved);
        }
    }

    pub fn pause(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::SeqCst);
    }

    pub fn stop(&self) {
        self.signal.stop();
        // Dropping the sender rejects a prompt that is waiting.
        lock(&self.shared.pending).take();
    }

    pub fn resume(&self) {
        self.signal.reset();
    }
}

fn overlay(app: &AppHandle, visible: bool) {
    if let Some(window) = app.get_webview_window("overlay") {
        let _ = if visible {
            window.show()
        } else {
            window.hide()
        };
    }
}

fn serve(
    mut executor: Executor<WindowsDesktop>,
    queue: Receiver<Job>,
    app: AppHandle,
    shared: Shared,
) {
    let mut next_id = 0;
    for job in queue {
        let status = lock(&shared.state).clone();
        executor.policy.control_enabled = status.control_enabled;
        executor.policy.apps = status.settings.rules.clone();
        let mut approve = |reason: &str| {
            next_id += 1;
            let (sender, answer) = channel();
            *lock(&shared.pending) = Some((next_id, sender));
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.set_focus();
            }
            let prompt = Approval {
                id: next_id,
                reason: reason.to_string(),
            };
            app.emit("approval", prompt).is_ok() && answer.recv().unwrap_or(false)
        };
        match job {
            Job::Action(action, reply) => {
                let result = executor.execute(&action, &mut approve);
                let _ = reply.send(result.map_err(|e| e.to_string()));
            }
            Job::Task(task, messages) => {
                overlay(&app, true);
                let mut emit = |event: Event| {
                    let _ = app.emit("agent", event);
                };
                let outcome = match Provider::new(&status.settings.model, &lookup) {
                    Ok(provider) => {
                        let config: ToolConfig =
                            std::fs::read_to_string(shared.folder.join("tools.json"))
                                .ok()
                                .and_then(|t| serde_json::from_str(&t).ok())
                                .unwrap_or_default();
                        let (mut tools, errors) = Tools::start(config);
                        for text in errors {
                            emit(Event {
                                kind: "error",
                                text,
                            });
                        }
                        Agent {
                            executor: &mut executor,
                            provider: &provider,
                            tools: &mut tools,
                            screenshots: status.capture_consent,
                            only_apps: None,
                            max_steps: MAX_STEPS,
                            steering: Some(&messages),
                            paused: Some(&shared.paused),
                        }
                        .run(&task, &mut approve, &mut emit)
                    }
                    Err(e) => Outcome::Failed(e),
                };
                let (kind, text) = match outcome {
                    Outcome::Done(t) => ("done", t),
                    Outcome::Question(t) => ("question", t),
                    Outcome::Stopped => ("stopped", "stopped by the user".into()),
                    Outcome::Failed(t) => ("failed", t),
                };
                let history = History::new(&shared.folder);
                if let Err(e) =
                    history.add(&task, &format!("{kind}: {text}"), status.settings.keep_days)
                {
                    emit(Event {
                        kind: "error",
                        text: e.to_string(),
                    });
                }
                lock(&shared.state).running = false;
                emit(Event { kind, text });
                // Let the mascot say goodbye, unless a new task has started.
                let (later, state) = (app.clone(), shared.state.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(4500));
                    if !lock(&state).running {
                        overlay(&later, false);
                    }
                });
            }
        }
        let entries = &executor.audit.entries;
        lock(&shared.state).log = entries[entries.len().saturating_sub(SHOWN)..]
            .iter()
            .rev()
            .cloned()
            .collect();
    }
}
