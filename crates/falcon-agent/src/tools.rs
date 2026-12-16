//! External tools: MCP servers over stdio, and the optional Alineo delegator.
//! Tools never get desktop access, and their output is untrusted data. Every
//! call asks the user unless the config lists the tool under `allow`.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use falcon_core::StopSignal;

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ToolConfig {
    #[serde(default)]
    pub mcp: Vec<ServerConfig>,
    /// Command that reads a task on stdin and prints the result, e.g.
    /// `["bun", "integrations/alineo/bridge.ts"]`. Absent: no delegation.
    #[serde(default)]
    pub delegate: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub allow: Vec<String>,
}

/// Read a child's pipe on its own thread so a full pipe cannot stall it.
fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

struct Server {
    config: ServerConfig,
    child: Child,
    input: ChildStdin,
    output: Receiver<Value>,
    next_id: u64,
    tools: Vec<(String, String)>,
}

impl Server {
    fn start(config: ServerConfig) -> Result<Server, String> {
        let mut command = Command::new(&config.command);
        command.args(&config.args);
        // A tool server never inherits FALCON's model keys.
        for (name, _) in std::env::vars() {
            if name.ends_with("_API_KEY") {
                command.env_remove(name);
            }
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{}: {e}", config.name))?;
        let input = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let (sender, output) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(value) = serde_json::from_str(&line)
                    && sender.send(value).is_err()
                {
                    break;
                }
            }
        });
        let mut server = Server {
            config,
            child,
            input,
            output,
            next_id: 0,
            tools: Vec::new(),
        };
        server.request(
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "falcon", "version": env!("CARGO_PKG_VERSION") } }),
        )?;
        server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        let list = server.request("tools/list", json!({}))?;
        server.tools = list["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let about = t["description"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(200)
                    .collect();
                Some((t["name"].as_str()?.to_string(), about))
            })
            .collect();
        Ok(server)
    }

    fn send(&mut self, message: &Value) -> Result<(), String> {
        writeln!(self.input, "{message}").map_err(|e| format!("{}: {e}", self.config.name))
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        loop {
            let reply = self
                .output
                .recv_timeout(Duration::from_secs(30))
                .map_err(|_| format!("{} did not answer", self.config.name))?;
            if reply["id"] == id {
                return match reply.get("error") {
                    Some(e) => Err(e["message"].as_str().unwrap_or("tool error").to_string()),
                    None => Ok(reply["result"].clone()),
                };
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[derive(Default)]
pub struct Tools {
    servers: Vec<Server>,
    delegate: Vec<String>,
}

impl Tools {
    /// Servers that fail to start are reported and left out.
    pub fn start(config: ToolConfig) -> (Tools, Vec<String>) {
        let mut tools = Tools {
            delegate: config.delegate,
            ..Default::default()
        };
        let mut errors = Vec::new();
        for server in config.mcp {
            match Server::start(server) {
                Ok(s) => tools.servers.push(s),
                Err(e) => errors.push(e),
            }
        }
        (tools, errors)
    }

    /// Lines for the system prompt.
    pub fn describe(&self) -> String {
        let mut out = String::new();
        for s in &self.servers {
            for (name, about) in &s.tools {
                out += &format!(
                    "\n{{\"action\":\"tool\",\"name\":\"{}.{name}\",\"arguments\":{{}}}}  {about}",
                    s.config.name
                );
            }
        }
        if !self.delegate.is_empty() {
            out += "\n{\"action\":\"delegate\",\"task\":\"...\"}  hand research or code to a sandboxed agent that cannot see this desktop";
        }
        out
    }

    pub fn call(
        &mut self,
        name: &str,
        arguments: &Value,
        approve: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, String> {
        let (server, tool) = name
            .split_once('.')
            .ok_or("tool names look like server.tool")?;
        let server = self
            .servers
            .iter_mut()
            .find(|s| s.config.name == server)
            .filter(|s| s.tools.iter().any(|(n, _)| n == tool))
            .ok_or_else(|| format!("there is no tool `{name}`"))?;
        if !server.config.allow.iter().any(|a| a == tool) {
            let shown: String = arguments.to_string().chars().take(300).collect();
            if !approve(&format!("run the tool {name} with {shown}")) {
                return Err("rejected by the user".into());
            }
        }
        let result = server.request(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        )?;
        Ok(result["content"].to_string())
    }

    pub fn delegate(
        &mut self,
        task: &str,
        approve: &mut dyn FnMut(&str) -> bool,
        stop: &StopSignal,
    ) -> Result<String, String> {
        let (program, args) = self
            .delegate
            .split_first()
            .ok_or("delegation is not configured")?;
        if !approve(&format!("delegate to a sandboxed agent: {task}")) {
            return Err("rejected by the user".into());
        }
        // The bridge needs a model key for the sandbox, so it keeps the environment.
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        child
            .stdin
            .take()
            .ok_or("no stdin")?
            .write_all(task.as_bytes())
            .map_err(|e| e.to_string())?;
        let output = drain(child.stdout.take());
        let errors = drain(child.stderr.take());
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            // The stop button and Esc twice end a delegation too.
            if stop.is_stopped() {
                let _ = child.kill();
                let _ = child.wait();
                return Err("stopped".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        if status.success() {
            Ok(output.join().unwrap_or_default())
        } else {
            Err(errors
                .join()
                .unwrap_or_default()
                .lines()
                .last()
                .unwrap_or("the delegate failed")
                .to_string())
        }
    }
}
