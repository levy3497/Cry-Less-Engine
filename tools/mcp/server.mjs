import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { z } from "zod";
import { serialExchange } from "./exchange.mjs";

const options = process.argv.slice(2);
let role = "author";
if (options.length >= 5 && options.at(-2) === "--role") {
  role = options.pop();
  options.pop();
}
if (!["author", "player", "evaluator"].includes(role) || options.length > 4) throw Error("Invalid session configuration");
const [binary, project, captures, backend] = options;
if (!binary || !project || !captures) throw Error("Expected ENGINE PROJECT CAPTURES [vulkan|dx12] [--role ROLE]");
const server = new McpServer({ name: "cryless", version: "0.1.0" });
const engine = spawn(binary, ["session", "--project", project, "--captures", captures,
  ...(backend ? ["--backend", backend] : []), "--role", role],
  { stdio: ["pipe", "pipe", "inherit"] });
const replies = createInterface({ input: engine.stdout })[Symbol.asyncIterator]();
const shutdown = () => {
  if (engine.stdin.writableEnded) return;
  engine.stdin.end();
  const deadline = setTimeout(() => engine.kill("SIGKILL"), 5000);
  deadline.unref();
  engine.once("close", () => clearTimeout(deadline));
};
process.stdin.on("end", shutdown);
const hostPipeError = () => {
  process.exitCode = 1;
  shutdown();
  void server.close().catch(() => {});
};
process.stdin.on("error", hostPipeError);
process.stdout.on("error", hostPipeError);
engine.stdin.on("error", () => engine.kill());
engine.on("error", err => console.error(err.message));
engine.on("close", code => {
  if (process.exitCode !== 1) process.exitCode = code ?? 1;
});

let serial = 0;
const exchange = serialExchange(async (op, args) => {
  const request_id = String(++serial);
  const line = JSON.stringify({ ...args, schema: 1, request_id, op });
  if (Buffer.byteLength(line) > 65536) throw Error("Request exceeds 65536 bytes. For large meshes use f32le: (docs/referencia/cenas.md).");
  if (!engine.stdin.writable) throw Error("Engine session ended. Reconnect to start another session.");
  engine.stdin.write(line + "\n");
  const { done, value } = await replies.next();
  if (done) throw Error("Engine closed before replying. Reconnect to start another session.");
  const result = JSON.parse(value);
  if (result.request_id !== request_id) throw Error("Unexpected engine reply ID");
  return { isError: !result.ok, structuredContent: result,
    content: [{ type: "text", text: value }] };
}, { onStall: () => engine.kill("SIGKILL") });
const allowed = new Set(["project.open", "project.capabilities","game.action","scene.state", "scene.page", "run.start", "run.state", "run.stop",
  "game.state", "game.events", "game.ray", "game.step", "game.reset", "run.describe"]);
if (role === "evaluator") {
  allowed.add("run.capture");
  allowed.add("diagnostics.list");
}
function tool(op, description, schema) {
  if (role !== "author" && !allowed.has(op)) return;
  server.registerTool(op.replace(".", "_"), { description, inputSchema: z.strictObject(schema) },
    (args, { signal }) => {
      if (op === "diagnostics.list" && args.project_id === null) args = {};
      return exchange(signal, op, args);
    });
}

import { id, vec, camera, transform, object, state } from "./schema.mjs";
tool("project.open", "Open the configured project once and return its project ID.", {});
tool("scene.import", "Install a static GLB scene by catalog ID.", {project_id: id, asset_id: id});
tool("asset.inspect", "Inspect a catalog asset by ID in the isolated decoder.", {project_id: id, asset_id: id});
tool("asset.list", "Inspect loaded meshes, reference counts, graphics preparation and optional project catalog.", { project_id: id });
tool("scene.state", "Read the installed scene, status and revision, even if stopped.", { project_id: id });
const offset = z.int().nonnegative();
tool("scene.page", "Read scene objects by ids (cheapest), or a page (offset and limit) of objects, mesh metadata (catalog=true) or triangles (mesh ID). Returns revision and scene_id.", {
  project_id: id, run_id:id.optional(), expected_revision: id.optional(), offset: offset.optional(), limit: z.int().min(1).max(128).optional(),
  ids: z.array(id).min(1).max(128).optional(),
  mesh: id.optional(), catalog: z.boolean().optional(),
});
tool("scene.batch", "Atomically retain optional prefixes then append objects or meshes. extend=true appends triangles to existing meshes.", {
  project_id: id, scene_id: id, expected_revision: id, objects: state.shape.objects.optional(),
  meshes: state.shape.meshes, extend: z.boolean().optional(), keep_objects: offset.optional(), keep_meshes: offset.optional(),
});
tool("scene.load", "Load an immutable snapshot into an empty session.", {project_id: id, snapshot: id});
tool("scene.save", "Publish a new immutable snapshot of the stopped scene.", {
  project_id: id, scene_id: id, expected_revision: id,
});
tool("scene.release", "Unload a stopped scene if expected_revision matches scene_state.", {
  project_id: id, scene_id: id, expected_revision: id.optional(),
});
tool("scene.create", "Load a scene. A mesh is box:[w,h,d], plane:[w,d] or sphere:radius (optional center, segments), or triangles: arrays or f32le: + Base64 of little-endian XYZ float32 triples (9 floats per face).", { project_id: id, state });
tool("scene.edit", "Apply an atomic batch to a stopped scene. transform changes only the fields given. Returns the new revision, changed objects and removed IDs, not the scene. If a response is lost, read scene_page before retrying.", {
  project_id: id, scene_id: id, expected_revision: id,
  ops: z.array(z.discriminatedUnion("op", [
    z.strictObject({ op: z.literal("add"), object }),
    z.strictObject({ op: z.literal("remove"), id }),
    z.strictObject({ op: z.literal("transform"), id, transform }),
    z.strictObject({ op: z.literal("camera"), camera }),
  ])).max(128),
});
const dimension = z.int().min(1).max(4096).optional();
tool("run.start", "Open a window and report the first rendered frame. Supply both dimensions in physical pixels (at most 2073600 pixels), or omit both for 768 x 512. Set fullscreen=true for borderless fullscreen or control=commanded to drive it by steps.", {
  project_id: id, scene_id: id, control: z.enum(["commanded","hybrid"]).optional(), headless:z.boolean().optional(), ...(role === "author" ? {walk:z.strictObject({object:id,step_cue:id.optional(),speed_mm_s:z.int().min(1).max(60000),surfaces:z.array(z.strictObject({min:z.array(z.int()).length(2),max:z.array(z.int()).length(2),heights:z.array(z.int()).length(2)})).max(32).optional()}).optional()} : {}), width: dimension, height: dimension, fullscreen: z.boolean().optional(),
});
tool("run.state", "Inspect the full run or set summary=true for frame, IDs and mesh references without geometry.", { run_id: id, summary: z.boolean().optional() });
tool("run.describe", "Read what is on screen as text: per object the pixel rect, color or material and whether it is out of frame; visible texts and ready warnings. Works headless and ignores occlusion. Prefer this to captures; capture only to judge looks. changes=true returns only objects that differ from the previous call.", {
  run_id: id, offset: z.int().nonnegative().optional(), limit: z.int().min(1).max(128).optional(), changes: z.boolean().optional(),
});
tool("run.capture", "Save the next frame as PPM and return its relative filename.", { run_id: id });
tool("run.stop", "Close the window and retain the scene for another run.", { run_id: id });
const progress = { run_id: id, round_id: z.int().min(1), expected_step: z.int().min(0) };
tool("project.capabilities", "Discover actions and control mode for the installed scene.", {project_id:id});
tool("game.action", "Perform a declared action once and advance logical time.", {...progress,action:id,steps:z.int().min(1).max(120)});
tool("game.state", "Read the commanded game without advancing it. Query here if a mutation response was lost.", { run_id: id });
tool("game.events", "Read retained logical events without consuming them. Omit cursor to start at retained history; inspect dropped and reset errors.", {
  run_id:id, cursor:z.strictObject({generation:z.int().min(1),seq:z.int().nonnegative(),run_id:id.optional()}).optional(), limit:z.int().min(1).max(128),
});
tool("game.ray", "First solid collider on the segment from→to in metres, or hit:null. Sensors do not block; ignore skips one object (the actor, when casting from it). radius_m sweeps a ball instead; point_m is then where its centre stops. Does not advance time.", {
  run_id:id, from:vec, to:vec, radius_m:z.number().min(0.01).max(10).optional(), ignore:id.optional(),
});
tool("game.step", "Advance at most 120 steps if the run, round and expected step match. Stops at victory.", {
  ...progress, direction: z.enum(["neutral", "W", "A", "S", "D", "WA", "WD", "SA", "SD"]), jump: z.boolean().optional(), steps: z.int().min(1).max(120),
});
tool("game.reset", "Start a new round if the run, round and expected step match.", progress);
tool("diagnostics.list", "Get up to 128 recent session errors.", { project_id: id.nullish() });
await server.connect(new StdioServerTransport());
