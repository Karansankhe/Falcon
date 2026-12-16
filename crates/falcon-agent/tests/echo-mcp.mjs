// A minimal MCP server for the client test: one tool that echoes its input.
import { createInterface } from "node:readline";

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  if (id === undefined) return;
  const result =
    method === "tools/list"
      ? { tools: [{ name: "echo", description: "Echo text" }] }
      : method === "tools/call"
        ? { content: [{ type: "text", text: `echo: ${params.arguments.text}` }] }
        : { protocolVersion: "2025-06-18", capabilities: {} };
  console.log(JSON.stringify({ jsonrpc: "2.0", id, result }));
});
