// The main screen against a fake Tauri host. `bun test`
import { GlobalRegistrator } from "@happy-dom/global-registrator";

GlobalRegistrator.register();

import { afterEach, beforeEach, expect, mock, test } from "bun:test";

const calls: [string, Record<string, unknown> | undefined][] = [];
const listeners = new Map<string, (e: { payload: unknown }) => void>();
let refuse: string | null = null;

void mock.module("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args?: Record<string, unknown>) => {
    calls.push([command, args]);
    if (command === "say" && refuse) throw refuse;
    if (command !== "status") return command === "history" ? [] : undefined;
    return {
      controlEnabled: true,
      captureConsent: false,
      stopped: false,
      paused: false,
      running: false,
      settings: { model: "gemini:test", rules: {}, keep_days: 30 },
      log: [],
    };
  },
}));
void mock.module("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (e: { payload: unknown }) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  },
}));

const { act, cleanup, fireEvent, render } = await import("@testing-library/react");
const { App } = await import("../src/App");

const emit = (name: string, payload: unknown) => act(async () => listeners.get(name)?.({ payload }));
const sent = (command: string) => calls.filter(([c]) => c === command).map(([, args]) => args);

beforeEach(() => {
  calls.length = 0;
  refuse = null;
  Object.assign(globalThis, { speechSynthesis: { cancel() {}, speak() {} } });
});
afterEach(cleanup);

test("a new task starts a new timeline, a redirect adds to it", async () => {
  const screen = render(<App />);
  await screen.findByText("FALCON");
  await emit("agent", { kind: "done", text: "old result" });
  await emit("agent", { kind: "task", text: "new task" });
  await emit("agent", { kind: "you", text: "redirect" });
  expect(screen.queryByText("old result")).toBeNull();
  expect(screen.getByText("new task")).toBeDefined();
  expect(screen.getByText("redirect")).toBeDefined();
});

test("approval sends the answer for that request only once", async () => {
  const screen = render(<App />);
  await screen.findByText("FALCON");
  await emit("approval", { id: 7, reason: "click `Send` in mail.exe" });
  await act(async () => fireEvent.click(screen.getByText("Reject")));
  expect(sent("answer")).toEqual([{ id: 7, approved: false }]);
  expect(screen.queryByText("Reject")).toBeNull();
});

test("a message that cannot be sent stays in the box", async () => {
  refuse = "turn on computer control first";
  const screen = render(<App />);
  const box = (await screen.findByLabelText("Instruction")) as HTMLInputElement;
  await act(async () => fireEvent.change(box, { target: { value: "open notes" } }));
  await act(async () => fireEvent.submit(box.closest("form")!));
  expect(sent("say")).toEqual([{ text: "open notes" }]);
  expect(box.value).toBe("open notes");
  expect(screen.getByRole("alert").textContent).toContain("turn on computer control");
});
