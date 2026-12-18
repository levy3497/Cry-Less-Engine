import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { z } from "zod";

const [binary, project, captures] = process.argv.slice(2);
if (!binary || !project || !captures) throw Error("Expected ENGINE PROJECT CAPTURES");
const server = new McpServer({ name: "cryless", version: "0.1.0" });
const engine = spawn(binary, ["session", "--project", project, "--captures", captures],
  { stdio: ["pipe", "pipe", "inherit"] });
const replies = createInterface({ input: engine.stdout })[Symbol.asyncIterator]();
const shutdown = () => engine.stdin.end();
process.stdin.on("end", shutdown);
process.stdout.on("error", shutdown);
engine.stdin.on("error", () => engine.kill());
engine.on("error", err => console.error(err.message));
engine.on("close", code => {
  process.exitCode = code ?? 1;
  process.stdin.pause();
});

let serial = 0;
let busy = false;
function tool(op, description, schema) {
  server.registerTool(op.replace(".", "_"), { description, inputSchema: z.strictObject(schema) },
    async args => {
      if (busy) throw Error("Session busy. Retry after the pending call.");
      busy = true;
      try {
        const request_id = String(++serial);
        const line = JSON.stringify({ ...args, schema: 1, request_id, op });
        if (Buffer.byteLength(line) > 65536) throw Error("Request exceeds 65536 bytes");
        engine.stdin.write(line + "\n");
        const { value } = await replies.next();
        const result = JSON.parse(value);
        if (result.request_id !== request_id) throw Error("Unexpected reply ID");
        return { isError: !result.ok, structuredContent: result,
          content: [{ type: "text", text: value }] };
      } finally {
        busy = false;
      }
    });
}

const id = z.string().regex(/^[A-Za-z0-9_-]{1,64}$/);
const vec = z.array(z.number()).length(3);
const state = z.strictObject({
  id,
  camera: z.strictObject({ position: vec, target: vec, fov_y_degrees: z.number().min(10).max(120) }),
  objects: z.array(z.strictObject({ id, transform: z.strictObject({
    position: vec, rotation_degrees: vec, scale: vec,
  }) })).max(32),
});
tool("project.open", "Open the configured project once and return its project ID.", {});
tool("scene.create", "Create the session's one in-memory scene of textured cubes.", { project_id: id, state });
tool("run.start", "Open a window and report the first rendered frame.", { project_id: id, scene_id: id });
tool("run.state", "Inspect camera, objects, frame and graphics device.", { run_id: id });
tool("run.capture", "Save the next frame as PPM and return its relative filename.", { run_id: id });
tool("run.stop", "Close the window and retain the scene for another run.", { run_id: id });
tool("diagnostics.list", "Get up to 128 recent session errors.", { project_id: id.optional() });
await server.connect(new StdioServerTransport());
