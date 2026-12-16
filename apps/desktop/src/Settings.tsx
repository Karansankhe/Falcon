import { useEffect, useState } from "react";
import { api, type AppRule, type Status, type WindowInfo } from "./api";

type Run = (work: () => Promise<unknown>) => Promise<void>;

const KEYS = ["GEMINI_API_KEY", "OPENAI_API_KEY", "ANTHROPIC_API_KEY", "OPENROUTER_API_KEY", "DEEPSEEK_API_KEY"];

export function Settings({ status, run }: { status: Status; run: Run }) {
  const [model, setModel] = useState(status.settings.model);
  const [days, setDays] = useState(status.settings.keep_days);
  const [keyName, setKeyName] = useState(KEYS[0] ?? "");
  const [key, setKey] = useState("");
  const [tools, setTools] = useState("");
  const [windows, setWindows] = useState<WindowInfo[]>([]);
  const [preview, setPreview] = useState<string | null>(null);

  const reload = () => void run(async () => setWindows(await api.windows()));
  useEffect(() => {
    reload();
    void run(async () => setTools(await api.toolConfig()));
  }, []);

  const apps = [...new Set([...windows.map((w) => w.app), ...Object.keys(status.settings.rules)])];

  return (
    <>
      <section className="card">
        <h3>Model</h3>
        <input aria-label="Model" value={model} onChange={(e) => setModel(e.target.value)} />
        <p>provider:model. Providers: gemini, openai, anthropic, openrouter, deepseek, ollama, lmstudio, vllm, openai-compatible.</p>
        <label>
          Keep history for{" "}
          <input type="number" min={0} value={days} onChange={(e) => setDays(Number(e.target.value))} /> days
        </label>
        <button onClick={() => void run(() => api.setPreferences(model, days))}>Save</button>
      </section>

      <section className="card">
        <h3>API keys</h3>
        <select aria-label="Key" value={keyName} onChange={(e) => setKeyName(e.target.value)}>
          {KEYS.map((k) => (
            <option key={k}>{k}</option>
          ))}
        </select>
        <input type="password" aria-label="Key value" value={key} onChange={(e) => setKey(e.target.value)} />
        <button
          disabled={!key}
          onClick={() => void run(async () => (await api.saveKey(keyName, key), setKey("")))}
        >
          Save
        </button>
        <button onClick={() => void run(() => api.saveKey(keyName, ""))}>Remove</button>
        <p>Stored in Windows Credential Manager. A saved key takes priority over the environment variable.</p>
      </section>

      <section className="card">
        <h3>App permissions</h3>
        <button onClick={reload}>Refresh</button>
        <ul className="list">
          {apps.map((app) => (
            <li key={app}>
              <span>{app}</span>
              <select
                aria-label={`Permission for ${app}`}
                value={status.settings.rules[app] ?? "ask"}
                onChange={(e) => void run(() => api.setRule(app, e.target.value as AppRule))}
              >
                <option value="ask">Ask</option>
                <option value="allow">Allow</option>
                <option value="deny">Block and hide from the model</option>
              </select>
            </li>
          ))}
        </ul>
      </section>

      <section className="card">
        <h3>Tools and delegation</h3>
        <textarea aria-label="Tool configuration" rows={8} value={tools} onChange={(e) => setTools(e.target.value)} />
        <button onClick={() => void run(() => api.saveToolConfig(tools))}>Save</button>
        <p>MCP servers run as programs on this PC. Only add ones you trust.</p>
      </section>

      <section className="card">
        <h3>Screen preview</h3>
        <button
          disabled={!status.captureConsent}
          onClick={() =>
            void run(async () => {
              const primary = (await api.displays()).find((d) => d.primary);
              if (primary) setPreview(await api.screenshot(primary.id));
            })
          }
        >
          Capture
        </button>
        {preview && status.captureConsent && <img src={preview} alt="Latest screen capture" className="preview" />}
      </section>
    </>
  );
}
