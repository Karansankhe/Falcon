import { invoke } from "@tauri-apps/api/core";

export interface WindowRef {
  handle: number;
  pid: number;
  started: number;
}

export interface WindowInfo {
  window: WindowRef;
  app: string;
  title: string;
  elevated: boolean;
}

export interface DisplayInfo {
  id: number;
  primary: boolean;
}

export type AppRule = "allow" | "ask" | "deny";

export interface Status {
  controlEnabled: boolean;
  captureConsent: boolean;
  stopped: boolean;
  paused: boolean;
  running: boolean;
  settings: { model: string; rules: Record<string, AppRule>; keep_days: number };
  log: { action: string; app: string; outcome: string; at_ms: number }[];
}

export interface Approval {
  id: number;
  reason: string;
}

export interface AgentEvent {
  kind: string;
  text: string;
}

export interface Task {
  at: number;
  task: string;
  outcome: string;
}

export const api = {
  status: () => invoke<Status>("status"),
  windows: () => invoke<WindowInfo[]>("windows"),
  displays: () => invoke<DisplayInfo[]>("displays"),
  setCaptureConsent: (enabled: boolean) => invoke<void>("set_capture_consent", { enabled }),
  setControl: (enabled: boolean) => invoke<void>("set_control", { enabled }),
  setRule: (app: string, rule: AppRule) => invoke<void>("set_rule", { app, rule }),
  setPreferences: (model: string, keepDays: number) => invoke<void>("set_preferences", { model, keepDays }),
  saveKey: (name: string, key: string) => invoke<void>("save_key", { name, key }),
  screenshot: (display: number) => invoke<string>("screenshot", { display }),
  transcribe: (audio: string) => invoke<string>("transcribe", { audio }),
  say: (text: string) => invoke<void>("say", { text }),
  pause: (paused: boolean) => invoke<void>("pause", { paused }),
  answer: (id: number, approved: boolean) => invoke<void>("answer", { id, approved }),
  stop: () => invoke<void>("stop"),
  resume: () => invoke<void>("resume"),
  history: () => invoke<Task[]>("history"),
  forget: (index: number | null) => invoke<void>("forget", { index }),
  toolConfig: () => invoke<string>("tool_config"),
  saveToolConfig: (text: string) => invoke<void>("save_tool_config", { text }),
};
