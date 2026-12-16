/**
 * Optional Alineo delegation. Reads a task on stdin, runs it in an isolated
 * sandbox and prints the agent's text. The sandbox has no access to this
 * desktop; FALCON treats whatever it returns as untrusted data.
 *
 * Setup: Docker running, `bunx alineo init` in this folder once, and a model key
 * in GEMINI_API_KEY or GOOGLE_API_KEY.
 */
import { SQLiteAdapter } from "@alineo-labs/sqlite";
import { Alineo } from "alineo";
import { existsSync, mkdirSync, readFileSync } from "node:fs";

process.chdir(import.meta.dir);

const task = (await Bun.stdin.text()).trim();
const key = process.env["GEMINI_API_KEY"] ?? process.env["GOOGLE_API_KEY"];
if (!task) throw new Error("no task on stdin");
if (!key) throw new Error("set GEMINI_API_KEY for the sandbox agent");

mkdirSync(".alineo", { recursive: true });

// OpenSandbox can name its proxy `host.docker.internal`, which Windows often
// resolves to an old address. The proxy is the server itself, so use the URL
// that already reaches it.
const config = existsSync("alineo.config.json") ? JSON.parse(readFileSync("alineo.config.json", "utf8")) : {};
const server = new URL(config.serverUrl ?? "http://127.0.0.1:8080");
const direct = globalThis.fetch;
globalThis.fetch = Object.assign((input: Parameters<typeof fetch>[0], init?: RequestInit) => {
  const url = new URL(input instanceof Request ? input.url : input);
  if (url.hostname !== "host.docker.internal" || url.port !== server.port) return direct(input, init);
  url.hostname = server.hostname;
  return direct(input instanceof Request ? new Request(url, input) : url, init);
}, { preconnect: direct.preconnect });

// Never leave FALCON waiting on a sandbox that does not answer.
const limit = Number(process.env["FALCON_DELEGATE_SECONDS"] ?? 600);
setTimeout(() => {
  console.error(`no result after ${limit} seconds`);
  process.exit(1);
}, limit * 1000).unref();
const spec = {
  name: `falcon-${Date.now()}`,
  harness: "pi",
  model: process.env["FALCON_DELEGATE_MODEL"] ?? "gemini-2.5-flash",
  // The key enters the sandbox: use one with a low spending limit.
  env: { GEMINI_API_KEY: key },
  resources: { cpu: "1000m", memory: "2Gi" },
};

const agent = await Alineo.start(spec, { adapter: new SQLiteAdapter(".alineo/ledger.db") });
try {
  // Read every event: an empty answer must fail with its reason, not succeed.
  let answered = false;
  let reason = "the sandbox agent returned no answer";
  for await (const event of agent.prompt(task)) {
    if (event.type === "text") {
      answered ||= event.text.trim() !== "";
      process.stdout.write(event.text);
    } else if (event.type === "auto_retry_start") {
      reason = event.errorMessage;
    } else if (event.type === "message_end") {
      const failure = (event.message as { errorMessage?: string }).errorMessage;
      if (failure) reason = failure;
    }
  }
  if (!answered) throw new Error(reason.replace(/\s+/g, " ").slice(0, 300));
} catch (error) {
  await agent.close();
  // One line: FALCON shows the last line of stderr.
  console.error(String(error));
  process.exit(1);
}
await agent.close();
// The SDK can leave a connection open, which would keep the process alive.
process.exit(0);
