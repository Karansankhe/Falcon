import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type AgentEvent, type Approval, type Status, type Task } from "./api";
import { Falcon, friendly, moodFor, type Mood } from "./Falcon";
import { Icon } from "./Icon";
import { Settings } from "./Settings";
import { startRecording } from "./voice";

type Tab = "task" | "history" | "settings";

const FINAL = ["done", "question", "stopped", "failed"];
const TABS = [
  ["task", "New task", "spark"],
  ["history", "History", "clock"],
  ["settings", "Settings", "gear"],
] as const;
const IDEAS = [
  "Open Calculator and multiply 37 by 48",
  "Open Notepad and write a short to-do list",
  "Tell me what is on the window in front",
];
const SAYS: Record<Mood, string> = {
  idle: "Ready when you are.",
  working: "Working on it…",
  asking: "I need your OK.",
  listening: "I'm listening.",
  paused: "Paused. I'll wait.",
  done: "All done!",
  failed: "That didn't work.",
};

export function App() {
  const [tab, setTab] = useState<Tab>("task");
  const [status, setStatus] = useState<Status | null>(null);
  const [events, setEvents] = useState<AgentEvent[]>([]);
  const [history, setHistory] = useState<Task[]>([]);
  const [approval, setApproval] = useState<Approval | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [speak, setSpeak] = useState(false);
  const [recording, setRecording] = useState(false);
  const [transcribing, setTranscribing] = useState(false);
  const recorder = useRef<Promise<() => Promise<string>> | null>(null);
  const speaking = useRef(speak);
  speaking.current = speak;

  const refresh = useCallback(async () => {
    try {
      setStatus(await api.status());
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const loadHistory = useCallback(async () => {
    try {
      setHistory((await api.history()) ?? []);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const run = useCallback(
    async (work: () => Promise<unknown>) => {
      setError(null);
      try {
        await work();
      } catch (e) {
        setError(String(e));
      }
      await refresh();
    },
    [refresh],
  );

  useEffect(() => {
    void refresh();
    void loadHistory();
    // Esc twice stops from outside the UI, so the status is polled.
    const timer = setInterval(() => void refresh(), 1000);
    const approvals = listen<Approval>("approval", (e) => setApproval(e.payload));
    const agent = listen<AgentEvent>("agent", ({ payload }) => {
      setEvents((all) => (payload.kind === "task" ? [payload] : [...all.slice(-199), payload]));
      if (FINAL.includes(payload.kind)) {
        setApproval(null);
        void loadHistory();
        if (speaking.current) speechSynthesis.speak(new SpeechSynthesisUtterance(payload.text));
      }
    });
    return () => {
      clearInterval(timer);
      void approvals.then((off) => off());
      void agent.then((off) => off());
    };
  }, [refresh, loadHistory]);

  const send = (message: string) => {
    if (!message.trim()) return;
    speechSynthesis.cancel();
    setText("");
    setTab("task");
    // A message that cannot be sent (or a transcription) is not lost.
    void run(() => api.say(message).catch((e) => (setText(message), Promise.reject(e))));
  };

  const talk = () => {
    speechSynthesis.cancel();
    setRecording(true);
    recorder.current = startRecording();
  };
  const release = () => {
    const pending = recorder.current;
    recorder.current = null;
    if (!pending) return;
    setRecording(false);
    setTranscribing(true);
    void run(async () => {
      try {
        const stop = await pending;
        send(await api.transcribe(await stop()));
      } finally {
        setTranscribing(false);
      }
    });
  };

  const answer = (approved: boolean) => {
    if (!approval) return;
    const { id } = approval;
    setApproval(null);
    void run(() => api.answer(id, approved));
  };

  if (!status) {
    return (
      <div className="loading">
        <Falcon mood="idle" />
        <p>{error ?? "Waking up…"}</p>
      </div>
    );
  }

  const last = [...events].reverse().find((e) => e.kind !== "result");
  const mood: Mood = approval
    ? "asking"
    : recording
      ? "listening"
      : status.paused && status.running
        ? "paused"
        : status.running
          ? "working"
          : last && FINAL.includes(last.kind)
            ? moodFor(last.kind)
            : "idle";
  const succeeded = history.filter((h) => h.outcome.startsWith("done")).length;

  return (
    <div className="shell">
      <aside>
        <div className="brand">
          <span className="mark">
            <Icon name="wing" />
          </span>
          <h1>FALCON</h1>
        </div>
        <nav>
          {TABS.map(([id, label, icon]) => (
            <button key={id} aria-pressed={tab === id} onClick={() => setTab(id)}>
              <Icon name={icon} />
              {label}
            </button>
          ))}
        </nav>
        <div className="buddy">
          <Falcon mood={mood} size={150} />
          <p>{SAYS[mood]}</p>
        </div>
      </aside>

      <main>
        <header>
          <div>
            <h2>{TABS.find(([id]) => id === tab)?.[1]}</h2>
            <p>Your computer. Your AI. Your control.</p>
          </div>
          <div className="controls">
            {status.running && <span className="live">Automating</span>}
            {status.running && (
              <button onClick={() => void run(() => api.pause(!status.paused))}>
                {status.paused ? "Continue" : "Pause"}
              </button>
            )}
            {status.stopped ? (
              <button onClick={() => void run(api.resume)}>Stopped. Reset</button>
            ) : (
              <button className="danger" onClick={() => void run(api.stop)}>
                Stop (Esc Esc)
              </button>
            )}
          </div>
        </header>

        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}

        {approval && (
          <section className="card approval" role="alertdialog" aria-label="Approval needed">
            <Icon name="shield" />
            <p>Allow FALCON to {approval.reason}?</p>
            <button className="primary" onClick={() => answer(true)}>
              Allow once
            </button>
            <button onClick={() => answer(false)}>Reject</button>
          </section>
        )}

        {tab === "task" && (
          <>
            <div className="stats">
              <Stat label="Tasks in history" value={history.length} />
              <Stat
                label="Completed"
                value={history.length ? `${Math.round((succeeded / history.length) * 100)}%` : "–"}
              />
              <Stat label="Actions this session" value={status.log.length} />
              <Stat label="Model" value={status.settings.model.split(":").slice(1).join(":")} small />
            </div>

            <section className="card composer">
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  send(text);
                }}
              >
                <input
                  aria-label="Instruction"
                  placeholder={status.running ? "Redirect the running task…" : "What should FALCON do?"}
                  value={text}
                  onChange={(e) => setText(e.target.value)}
                />
                <button
                  type="button"
                  className="mic"
                  disabled={transcribing}
                  onPointerDown={talk}
                  onPointerUp={release}
                  onPointerLeave={release}
                >
                  <Icon name="mic" />
                  {recording ? "Listening…" : transcribing ? "Transcribing…" : "Hold to talk"}
                </button>
                <button type="submit" className="primary" disabled={transcribing}>
                  Send
                </button>
              </form>
              <div className="chips">
                {IDEAS.map((idea) => (
                  <button key={idea} onClick={() => setText(idea)}>
                    {idea}
                  </button>
                ))}
              </div>
              <div className="switches">
                <Switch
                  checked={status.controlEnabled}
                  onChange={(on) => void run(() => api.setControl(on))}
                  title="Computer control"
                  note={`Window and control names go to ${status.settings.model}`}
                />
                <Switch
                  checked={status.captureConsent}
                  onChange={(on) => void run(() => api.setCaptureConsent(on))}
                  title="Screenshots"
                  note="Only of the window being worked on"
                />
                <Switch checked={speak} onChange={setSpeak} title="Speak results" note="Read the answer aloud" />
              </div>
            </section>

            <section className="card">
              <h3>Timeline</h3>
              {events.length === 0 && <p className="empty">Your task's steps will appear here.</p>}
              <ol className="timeline">
                {events.map((e, i) => (
                  <li key={i} className={e.kind}>
                    <b>{e.kind}</b>
                    <span>{friendly(e.kind, e.text)}</span>
                  </li>
                ))}
              </ol>
            </section>
          </>
        )}

        {tab === "history" && (
          <>
            <section className="card">
              <div className="row">
                <h3>Past tasks</h3>
                <button onClick={() => void run(async () => (await api.forget(null), setHistory([])))}>
                  Delete all
                </button>
              </div>
              {history.length === 0 && <p className="empty">Nothing yet.</p>}
              <ul className="list">
                {history.map((h, i) => (
                  <li key={`${h.at}-${i}`}>
                    <span title={h.outcome}>
                      <strong>{h.task}</strong>
                      <small>{h.outcome}</small>
                    </span>
                    <button
                      onClick={() =>
                        send(
                          h.outcome.startsWith("done")
                            ? h.task
                            : `Continue this unfinished task, checking the screen first: ${h.task}`,
                        )
                      }
                    >
                      {h.outcome.startsWith("done") ? "Run again" : "Resume"}
                    </button>
                    <button onClick={() => void run(async () => (await api.forget(i), await loadHistory()))}>
                      Delete
                    </button>
                  </li>
                ))}
              </ul>
            </section>
            <section className="card">
              <h3>Actions this session</h3>
              <ul className="list">
                {status.log.map((entry, i) => (
                  <li key={`${entry.at_ms}-${i}`}>
                    <span>
                      <strong>{entry.action}</strong>
                      <small>
                        {entry.app || "no app"} · {entry.outcome}
                      </small>
                    </span>
                  </li>
                ))}
              </ul>
            </section>
          </>
        )}

        {tab === "settings" && <Settings status={status} run={run} />}
      </main>
    </div>
  );
}

function Stat({ label, value, small }: { label: string; value: string | number; small?: boolean }) {
  return (
    <div className="card stat">
      <small>{label}</small>
      <strong className={small ? "small" : ""}>{value}</strong>
    </div>
  );
}

function Switch(props: { checked: boolean; onChange: (on: boolean) => void; title: string; note: string }) {
  return (
    <label className="switch">
      <input type="checkbox" checked={props.checked} onChange={(e) => props.onChange(e.target.checked)} />
      <i />
      <span>
        <strong>{props.title}</strong>
        <small>{props.note}</small>
      </span>
    </label>
  );
}
