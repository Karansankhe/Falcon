import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import type { AgentEvent, Approval } from "./api";
import { Falcon, friendly, moodFor, type Mood } from "./Falcon";

/** The mascot in the corner of the screen while a task runs. Clicks pass through it. */
export function Overlay() {
  // A new flight number replays the entrance.
  const [flight, setFlight] = useState(0);
  const [say, setSay] = useState("On it!");
  const [mood, setMood] = useState<Mood>("working");
  const [flying, setFlying] = useState(true);
  const plan = useRef("On it!");

  useEffect(() => {
    const events = listen<AgentEvent>("agent", ({ payload: { kind, text } }) => {
      if (kind === "task") {
        setFlight((n) => n + 1);
        plan.current = "On it!";
        setSay("On it!");
        setMood("working");
        return;
      }
      // "result: ok" adds no words, but it does mean any question has been answered.
      if (kind === "result" && !text.startsWith("error")) {
        setSay(plan.current);
        setMood("working");
        return;
      }
      if (kind === "action") plan.current = friendly(kind, text);
      setSay(friendly(kind, text));
      setMood(kind === "result" || kind === "action" || kind === "you" ? "working" : moodFor(kind));
    });
    const approvals = listen<Approval>("approval", ({ payload }) => {
      setSay(`May I ${payload.reason}? Answer in the FALCON window.`);
      setMood("asking");
    });
    return () => {
      void events.then((off) => off());
      void approvals.then((off) => off());
    };
  }, []);

  const finished = mood !== "working" && mood !== "asking";

  // Wings flap on the way in, and again when the goodbye is over.
  useEffect(() => {
    setFlying(true);
    const landed = setTimeout(() => setFlying(false), 1000);
    return () => clearTimeout(landed);
  }, [flight]);
  useEffect(() => {
    if (!finished) return;
    const off = setTimeout(() => setFlying(true), 3400);
    return () => clearTimeout(off);
  }, [finished, flight]);
  return (
    <div key={flight} className={`stage ${finished ? "leaving" : ""}`}>
      <div key={say} className="bubble">
        <p>{say}</p>
        <small>{mood === "working" ? "Press Esc twice to stop" : "FALCON"}</small>
      </div>
      <Falcon mood={mood} size={190} flying={flying} />
    </div>
  );
}
