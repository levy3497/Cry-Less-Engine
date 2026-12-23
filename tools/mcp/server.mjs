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
  "game.state", "game.events", "game.step", "game.reset", "run.describe"]);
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

const id = z.string().regex(/^[A-Za-z0-9_-]{1,64}$/);
const vec = z.array(z.number()).length(3);
const camera = z.strictObject({ position: vec, target: vec, fov_y_degrees: z.number() });
// Omitted: position and rotation 0, scale 1. In an edit, omitted keeps the current value.
const transform = z.strictObject({ position: vec.optional(), rotation_degrees: vec.optional(), scale: vec.optional() });
const object = z.strictObject({
  id, mesh: id.optional(), model: id.optional(), material: z.enum(["panel","fur_shell","fur_cards"]).optional(), transform: transform.optional(),
});
const pair=z.array(z.number()).length(2);
const colliderShape=z.discriminatedUnion("type",[
  z.strictObject({type:z.literal("box"),half_extents_m:vec}),
  z.strictObject({type:z.literal("sphere"),radius_m:z.number()}),
  z.strictObject({type:z.literal("capsule"),radius_m:z.number(),half_height_m:z.number()})
]);
const rgb=z.array(z.int().min(0).max(255)).length(3);
const space=z.enum(["uv","world_xz","world_vertical"]);
const layer=z.discriminatedUnion("type",[
 z.strictObject({type:z.literal("checker"),scale:pair,factor:z.number()}),
 z.strictObject({type:z.literal("band"),space,axis:z.int().min(0).max(1),center:z.number(),half_width:z.number(),mirrored:z.boolean().optional(),rgb}),
 z.strictObject({type:z.literal("rect"),space,scale:pair.optional(),repeat:z.array(z.boolean()).length(2).optional(),min:pair,max:pair,clip:z.array(pair).length(2).nullish(),normal_y_max:z.number().optional(),gap_x:z.number().optional(),rgb,gradient_to:rgb.nullish(),unlit:z.boolean().optional()}),
 z.strictObject({type:z.literal("side"),axis:z.int().min(0).max(2),threshold:z.number(),positive_rgb:rgb,negative_rgb:rgb}),
 z.strictObject({type:z.literal("edges"),space,scale:pair,lower_y:z.number(),uv_margin:z.number(),factor:z.number(),affect_unlit:z.boolean().optional()}),
 z.strictObject({type:z.literal("grid"),space,scale:pair,absolute:z.array(z.boolean()).length(2).optional(),width:pair,rgb})
]);
const model = z.strictObject({
  mesh: id.optional(), finish: id.optional(),
  collider: z.strictObject({kind:z.enum(["static","dynamic","sensor"]),shape:colliderShape,mass_kg:z.number().min(0.1).max(1000).optional(),offset_m:vec.optional(),group:z.int().min(0).max(4294967295).optional(),mask:z.int().min(0).max(4294967295).optional()}).optional(),
});
const state = z.strictObject({
  models: z.record(id, model).optional(),
  physics:z.strictObject({triggers:z.array(z.strictObject({sensor:id,signal:id})).max(32).optional(),actor:id,speed_m_s:z.number().min(0.001).max(600),colliders:z.array(z.strictObject({entity:id,kind:z.enum(["static","kinematic","sensor","dynamic"]),mass_kg:z.number().min(0.1).max(1000).optional(),
    shape:colliderShape,offset_m:vec.optional(),enabled:z.boolean().optional(),group:z.int().min(0).max(4294967295).optional(),mask:z.int().min(0).max(4294967295).optional()
  })).max(32).optional()}).optional(),
  environment: z.strictObject({
    floor: z.boolean(),
    palette: z.record(id, z.strictObject({
      layers:z.array(layer).max(4).optional(),unlit:z.boolean().optional(),checker:z.boolean().optional(), rgb: z.array(z.int().min(0).max(255)).length(3), cast:z.boolean().optional(), receive:z.boolean().optional()
    })).optional(),
    assignments: z.record(id, id).optional(),
  }).optional(),
  resources: z.array(z.strictObject({mesh:id,asset:id,primitive:z.int().nonnegative(),version:z.int().positive(),sha256:z.string().regex(/^[0-9a-f]{64}$/)})).optional(),
  playback:z.record(id,z.strictObject({clip:z.union([z.int().min(0).max(15),z.string().min(1).max(64)]),mode:z.enum(["once","loop","ping_pong","rest"]).optional(),phase_ticks:z.int().min(0).max(4294967295),rate:z.number().min(0).max(16)})).optional(),
  program: z.strictObject({
    actions: z.record(id, z.strictObject({
      cue:id.optional(), requires: id.optional(), signal: id.optional(), material:z.tuple([id,id]).optional(), move_to: z.tuple([id,vec]).optional(),
      camera: camera.optional(), camera_blend: z.int().min(1).max(3600).optional(), save: id.optional(), play: z.strictObject({entity:id,clip:z.union([z.int().min(0).max(15),z.string().min(1).max(64)]),mode:z.enum(["once","loop","ping_pong","rest"]).optional(),rate:z.number().min(0).max(16).optional(),blend:z.int().min(1).max(600).optional()}).optional(), outcome: z.enum(["success","failure","duration"]).optional(),
    })),
    timeline: z.array(z.strictObject({tick:z.int().positive(),action:id})).max(256).optional(),
    texts: z.array(z.strictObject({text:z.string().min(1).max(64),position:z.array(z.number().min(0).max(1)).length(2),size:z.int().min(1).max(8).optional(),color:z.array(z.int().min(0).max(255)).length(3).optional(),from:z.int().nonnegative().optional(),until:z.int().positive().optional(),signal:id.optional(),saved:id.optional(),outcome:z.enum(["success","failure","duration"]).optional()})).max(32).optional(),
    bindings: z.record(id,id).optional(), sensors:z.array(id).optional(),
    title:z.string().max(128).optional(), duration:z.int().positive().optional(),
  }).optional(),
  id,
  camera,
  sun: z.strictObject({ direction: vec, color: vec, intensity: z.number(), shadows: z.boolean().optional() }).optional(),
  ambient: vec.optional(), lights: z.array(z.strictObject({ position: vec, color: vec, intensity: z.number().min(0).max(100), range: z.number().positive().max(1000) })).max(4).optional(),
  meshes: z.array(z.strictObject({
    id, triangles: z.union([
      z.array(z.array(vec).length(3)).min(1),
      z.string().max(65536),
    ]).optional(),
    box: vec.optional(), plane: z.array(z.number()).length(2).optional(), sphere: z.number().optional(),
    segments: z.int().min(3).max(64).optional(), center: vec.optional(),
  })).optional(),
  objects: z.array(object),
});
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
tool("game.step", "Advance at most 120 steps if the run, round and expected step match. Stops at victory.", {
  ...progress, direction: z.enum(["neutral", "W", "A", "S", "D"]), steps: z.int().min(1).max(120),
});
tool("game.reset", "Start a new round if the run, round and expected step match.", progress);
tool("diagnostics.list", "Get up to 128 recent session errors.", { project_id: id.nullish() });
await server.connect(new StdioServerTransport());
