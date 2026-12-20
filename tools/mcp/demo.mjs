import { validatePpm, referencePoint } from "./ppm.mjs";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { appendFile, mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const revision = process.argv[2] ?? execFileSync("git", ["rev-parse", "HEAD"], {encoding:"utf8"}).trim();
assert.match(revision, /^[0-9a-f]{40}$/);
await mkdir("target/evidence", {recursive:true});
const dir = await mkdtemp(resolve("target/evidence/session-"));
const client = new Client({name:"cryless-demo", version:"1.0.0"});
const checks = [];
const check = (name, condition) => {
  assert.ok(condition, name);
  checks.push(name);
};
async function call(name, args = {}, expectedError = false) {
  const request = {name, arguments:args};
  const response = await client.callTool(request);
  const reply = response.structuredContent;
  await appendFile(join(dir, "calls.jsonl"), JSON.stringify({request, reply}) + "\n");
  assert.ok(reply, name + ": " + JSON.stringify(response.content));
  assert.equal(reply.schema, 1);
  assert.equal(reply.op, name.replace("_", "."));
  assert.equal(reply.ok, !expectedError, name + ": " + JSON.stringify(reply.error ?? reply));
  assert.equal(response.isError, expectedError);
  return expectedError ? reply : reply.data;
}

try {
  const env = Object.fromEntries(["DISPLAY","WAYLAND_DISPLAY","XDG_RUNTIME_DIR",
    "XAUTHORITY","VK_ICD_FILENAMES","LP_NUM_THREADS"].filter(k => process.env[k])
    .map(k => [k,process.env[k]]));
  await client.connect(new StdioClientTransport({
    command: process.execPath, env,
    args: [resolve("tools/mcp/server.mjs"),
      resolve(process.platform === "win32" ? "target/debug/cryless.exe" : "target/debug/cryless"),
      resolve("examples/projects/minimal"), dir],
  }));
  const {project_id, scenes} = await call("project_open");
  check("empty project", project_id === "demo" && scenes.length === 0);
  const state = {
    id:"principal", camera:{position:[3,3,6], target:[0,0,0], fov_y_degrees:40},
    objects:[{id:"alvo", transform:{position:[0,0,0], rotation_degrees:[0,0,0], scale:[1,1,1]}}],
  };
  const created = await call("scene_create", {project_id, state});
  const {scene_id} = created;
  assert.deepEqual(created.state, state);
  check("scene created", scene_id === state.id && created.project_id === project_id);

  const bad = await call("run_start", {project_id, scene_id:"ausente"}, true);
  check("missing scene refused", bad.error.code === "scene_not_found" && bad.error.scene_id === "ausente" && bad.error.action.length > 0 && !bad.data);
  const history = await call("diagnostics_list", {project_id});
  const event = history.events[0];
  check("correlated failure", history.events.length === 1 && event.request_id === bad.request_id &&
    event.code === bad.error.code && event.scene_id === "ausente" && event.run_id === null && event.severity === "error");

  const start = await call("run_start", {project_id, scene_id});
  const {run_id, display, backend, adapter} = start;
  const args = {run_id};
  check("first frame", /^run-[a-f0-9-]+$/.test(run_id) && start.frame > 0 && !!backend && !!adapter);
  check("display", display === (process.env.EXPECT_DISPLAY ?? (process.platform === "win32" ? "windows" : display)));
  const inspect = async () => {
    const data = await call("run_state", args);
    assert.deepEqual(data.state, state);
    assert.equal(data.project_id, project_id);
    assert.equal(data.scene_id, scene_id);
    assert.equal(data.run_id, run_id);
    assert.equal(data.status, "running");
    assert.ok(Number.isInteger(data.frame) && data.frame >= start.frame);
    return data.frame;
  };
  const first = await inspect();
  let before = first;
  for (let i = 0; i < 10 && before === first; i++) {
    await delay(200);
    before = await inspect();
  }
  check("state preserved and frames advancing", before > first);
  const shot = await call("run_capture", args);
  const after = await inspect();
  check("capture in range", shot.run_id === run_id && shot.scene_id === scene_id &&
    before <= shot.frame && shot.frame <= after);
  assert.match(shot.path, /^[a-z0-9-]+\.ppm$/);
  const pixels = await readFile(join(dir, shot.path));
  const offset = validatePpm(pixels, shot, start);
  check("PPM dimensions", shot.format === "ppm");
  const pixel = (x,y) => pixels.subarray(offset+3*(shot.width*y+x),offset+3*(shot.width*y+x)+3);
  const bg = pixel(0,0);
  const contrast = (x,y) => pixel(x,y).some((v,i) => Math.abs(v-bg[i]) > 60);
  const point = (x,y) => contrast(...referencePoint(x,y,shot.width,shot.height));
  check("centered geometry", !contrast(shot.width-1,shot.height-1) && !contrast(shot.width-1,0) && !contrast(0,shot.height-1)
    && point(384,256) && point(360,240) && point(408,272));
  assert.deepEqual(await call("diagnostics_list", {project_id}), history);
  check("no additional errors", history.dropped === 0);
  const stop = await call("run_stop", args);
  check("stopped", stop.run_id === run_id && stop.status === "stopped");
  await writeFile(join(dir, "result.json"), JSON.stringify({
    revision, platform:process.platform, display, backend, adapter, checks, shot, first, before, after
  }, null, 2));
  console.log("T4.2 OK", display, dir);
} finally {
  await client.close();
}
