import { spawnSync } from "node:child_process";
import { packState } from "../t5/replay.mjs";
import assert from "node:assert/strict";
import { readFile, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const captures = await mkdtemp(join(tmpdir(), "cryless-"));
const client = new Client({ name: "cryless-test", version: "1.0.0" });
const call = (name, args = {}) => client.callTool({ name, arguments: args });
try {
  await client.connect(new StdioClientTransport({
    command: process.execPath,
    // The SDK's default environment omits desktop sockets and Vulkan selection.
    env: Object.fromEntries(["DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR",
      "XAUTHORITY", "VK_ICD_FILENAMES", "LP_NUM_THREADS"]
      .filter(key => process.env[key]).map(key => [key, process.env[key]])),
    args: [resolve("tools/mcp/server.mjs"), resolve(process.argv[2]),
      resolve("examples/projects/minimal"), captures, ...(process.env.EXPECT_BACKEND ? [process.env.EXPECT_BACKEND] : [])],
  }));
  assert.equal((await client.listTools()).tools.length, 10);
  assert.equal((await call("project_open", { path: ".." })).isError, true);
  const { project_id } = (await call("project_open")).structuredContent.data;
  const { state } = JSON.parse(await readFile("examples/scenes/pair.json", "utf8"));
  assert.equal((await call("scene_create", { project_id, state })).structuredContent.ok, true);
  const bad = await call("run_start", { project_id, scene_id: "missing" });
  assert.equal(bad.isError, true);
  assert.equal(bad.structuredContent.error.scene_id, "missing");
  const history = (await call("diagnostics_list")).structuredContent.data.events;
  assert.equal(history.at(-1).request_id, bad.structuredContent.request_id);
  if (process.argv.includes("--live")) {
    const start = await call("run_start", { project_id, scene_id: state.id });
    assert.equal(start.structuredContent?.ok, true, start.content[0].text);
    const run = start.structuredContent.data;
    const args = { run_id: run.run_id };
    console.log(run.display, run.backend, run.adapter);
    if (process.env.EXPECT_DISPLAY) assert.equal(run.display, process.env.EXPECT_DISPLAY);
    if (process.env.EXPECT_BACKEND) assert.equal(run.backend.toLowerCase(), process.env.EXPECT_BACKEND);
    const shot = (await call("run_capture", args)).structuredContent.data;
    assert.equal((await readFile(join(captures, shot.path))).length, 1179663);
    assert.ok((await call("run_state", args)).structuredContent.data.frame >= shot.frame);
    assert.equal((await call("run_stop", args)).structuredContent.ok, true);
  }
  const readScene = async () => (await call("scene_state", { project_id })).structuredContent.data;
  const release = async scene_id => call("scene_release", {
    project_id, scene_id, expected_revision: (await readScene()).revision,
  });
  const assets = async () => (await call("asset_list", { project_id })).structuredContent.data.assets;
  assert.equal((await release(state.id)).structuredContent.ok, true);
  const twins = JSON.parse(await readFile("examples/scenes/pyramids.json", "utf8")).state;
  const create = () => call("scene_create", { project_id, state: twins });
  twins.objects[0].mesh = "missing";
  const missing = (await create()).structuredContent;
  assert.equal(missing.error.code, "asset_not_found");
  const lastEvent = async () => (await call("diagnostics_list")).structuredContent.data.events.at(-1);
  const reference = await lastEvent();
  assert.equal(reference.request_id, missing.request_id);
  assert.equal(reference.asset_id, "missing");
  assert.equal(reference.action, missing.error.action);
  assert.deepEqual(await assets(), []);
  twins.objects[0].mesh = "pyramid";
  const originalFace = twins.meshes[0].triangles[1];
  twins.meshes[0].triangles[1] = Array(3).fill([0,0,0]);
  const invalidFace = (await create()).structuredContent;
  const faceEvent = await lastEvent();
  assert.equal(faceEvent.request_id, invalidFace.request_id);
  assert.equal(faceEvent.code, "invalid_mesh");
  assert.equal(faceEvent.triangle_index, 1);
  assert.equal(faceEvent.asset_id, "pyramid");
  twins.meshes[0].triangles[1] = originalFace;
  assert.equal((await create()).structuredContent.ok, true);
  const loaded = { id: "pyramid", kind: "mesh", triangles: 6, references: 2, status: "loaded" };
  assert.deepEqual(await assets(), [loaded]);
  if (process.argv.includes("--live")) {
    for (let i = 0; i < 2; i++) {
      const start = await call("run_start", { project_id, scene_id: twins.id });
      assert.equal(start.structuredContent.ok, true, start.content[0].text);
      const { run_id } = start.structuredContent.data;
      assert.equal((await release(twins.id)).structuredContent.error.code, "already_running");
      assert.deepEqual(await assets(), [{ ...loaded, status: "prepared" }]);
      const shot = (await call("run_capture", { run_id })).structuredContent.data;
      const ppm = await readFile(join(captures, shot.path));
      const red = x => ppm[15 + 3 * (270 * 768 + x)];
      assert.ok(red(240) > 160 && red(384) < 100 && red(500) > 160);
      const report = (await call("run_state", { run_id })).structuredContent.data;
      assert.deepEqual(start.structuredContent.data.state, twins);
      assert.deepEqual(report.state, twins);
      assert.deepEqual(report.camera, { ...twins.camera, projection: "perspective" });
      assert.equal(report.mesh.triangles, 12);
      assert.deepEqual(report.uploads, { mesh_bytes: 288, uniform_bytes: 128, uniform_writes: 1 });
      assert.equal((await call("run_stop", { run_id })).structuredContent.ok, true);
      assert.deepEqual(await assets(), [loaded]);
    }
  }
  assert.equal((await release(twins.id)).structuredContent.ok, true);
  assert.deepEqual(await assets(), []);
  assert.equal((await call("run_start", { project_id, scene_id: twins.id })).structuredContent.error.code,
    "scene_not_found");
  twins.meshes[0].triangles.length = 1;
  assert.equal((await create()).structuredContent.ok, true);
  assert.deepEqual(await assets(), [{ ...loaded, triangles: 1 }]);
  assert.equal((await release(twins.id)).structuredContent.ok, true);
  const stale = await call("run_state", { run_id: "unknown", summary: true });
  assert.equal(stale.structuredContent.error.code, "run_not_found");
  assert.equal((await call("run_state", { run_id: "unknown", summary: "yes" })).structuredContent, undefined);
  if (process.argv.includes("--live")) {
    for (const faces of [1, 500]) {
      twins.meshes[0].triangles = Array(faces).fill(originalFace);
      assert.equal((await create()).structuredContent.ok, true);
      const run = (await call("run_start", { project_id, scene_id: twins.id })).structuredContent.data;
      const { run_id } = run;
      const full = await call("run_state", { run_id });
      const summary = await call("run_state", { run_id, summary: true });
      const data = summary.structuredContent.data;
      assert.deepEqual(full.structuredContent.data.state, twins);
      assert.ok(data.frame >= full.structuredContent.data.frame);
      assert.deepEqual(data, {
        run_id, project_id, scene_id: twins.id, frame: data.frame, status: "running",
        objects: twins.objects.map(({ id, mesh }) => ({ id, mesh })),
        assets: [{ ...loaded, status: "prepared", triangles: faces }],
      });
      for (const [mode, reply] of [["full", full], ["summary", summary]]) {
        const line = reply.content[0].text;
        assert.deepEqual(JSON.parse(line), reply.structuredContent);
        console.log({ faces, mode, frame: reply.structuredContent.data.frame,
          internalBytes: Buffer.byteLength(line), sdkBytes: Buffer.byteLength(JSON.stringify(reply)) });
      }
      assert.ok(JSON.stringify(summary).length < JSON.stringify(full).length);
      const again = await call("run_state", { run_id, summary: false });
      assert.deepEqual(again.structuredContent.data.state, twins);
      assert.equal((await call("run_stop", { run_id })).structuredContent.ok, true);
      assert.equal((await call("run_state", { run_id, summary: true })).structuredContent.error.code, "run_not_found");
      assert.equal((await release(twins.id)).structuredContent.ok, true);
    }
  }
  // Measure the reconstructed internal line, including the decimal request ID.
  const historyBefore = (await call("diagnostics_list")).structuredContent;
  let serial = Number(historyBefore.request_id);
  const decimal = [[0.1,0.2,0.3],[1.1,0.2,0.3],[0.1,1.2,0.3]];
  let retained;
  for (const size of [65535, 65536, 65537]) {
    const request_id = String(++serial);
    const lineBytes = () => Buffer.byteLength(JSON.stringify({
      project_id, state: twins, schema: 1, request_id, op: "scene.create",
    }));
    // Adjust the number of valid faces and then the ID length for the exact byte.
    const face = [[0.1111,0.2222,0.3333],[1.1111,0.2222,0.3333],[0.1111,1.2222,0.3]];
    twins.id = "t";
    twins.meshes[0].triangles = [];
    const count = Math.floor((size - lineBytes() + 1) / (JSON.stringify(face).length + 1));
    twins.meshes[0].triangles = Array(count).fill(face);
    twins.id += "t".repeat(size - lineBytes());
    assert.ok(count <= 1024 && twins.id.length <= 64);
    assert.equal(lineBytes(), size);
    const reply = await create();
    if (size <= 65536) {
      assert.equal(reply.structuredContent?.request_id, request_id, reply.content[0].text.slice(0,180));
      assert.equal(reply.structuredContent.ok, true);
      retained = twins.id;
      if (size === 65535) {
        assert.equal((await release(twins.id)).structuredContent.ok, true);
        serial += 2;
      }
    } else {
      assert.equal(reply.isError, true);
      assert.equal(reply.structuredContent, undefined);
      assert.match(reply.content[0].text, /65536/);
    }
  }
  const after = (await call("diagnostics_list")).structuredContent;
  assert.equal(after.request_id, String(++serial));
  assert.deepEqual(after.data, historyBefore.data);
  assert.equal((await assets())[0].references, 2);
  assert.equal((await release(retained)).structuredContent.ok, true);
  twins.id = "twins";
  twins.meshes[0].triangles = Array(500).fill(decimal);
  const returned = (await create()).structuredContent.data.state;
  assert.deepEqual(returned, twins);
  assert.equal((await release(twins.id)).structuredContent.ok, true);
  const packed = packState(returned);
  const restored = await call("scene_create", { project_id, state: packed });
  assert.deepEqual(restored.structuredContent.data.state, returned);
  assert.deepEqual(JSON.parse(restored.content[0].text), restored.structuredContent);
  assert.equal((await release(twins.id)).structuredContent.ok, true);
  const beforeInvalid = (await call("diagnostics_list")).structuredContent;
  twins.meshes[0].triangles = "f32le:bad";
  const rejected = await create();
  assert.equal(rejected.isError, true);
  assert.equal(rejected.structuredContent.error.reason, "incomplete_triangle");
  twins.meshes[0].triangles = "f32le:" + "A".repeat(48);
  const invalid = (await create()).structuredContent;
  assert.equal(invalid.request_id, String(Number(beforeInvalid.request_id) + 2));
  assert.equal(invalid.error.code, "invalid_mesh");
  assert.equal((await call("diagnostics_list")).structuredContent.data.events.at(-1).request_id,
    invalid.request_id);
  assert.deepEqual(await assets(), []);
  // JSON.stringify expands 1e-5. The state fits, but a single edit need not.
  const inspect = (input, status) => {
    const result = spawnSync(resolve(process.argv[2]), ["scene", "--stdin", "--inspect"], { input });
    assert.equal(result.status, status);
    return JSON.parse(result.stdout);
  };
  const tiny = [[1e-5,1e-5,1e-5],[1,1e-5,1e-5],[1e-5,1,1e-5]];
  twins.meshes[0].triangles = Array(958).fill(tiny);
  const original = JSON.stringify({ schema: 1, state: twins }).replaceAll("0.00001", "1e-5");
  const snapshot = inspect(original, 0).data.state;
  const edit = { schema: 1, state: snapshot };
  assert.ok(Buffer.byteLength(JSON.stringify(edit)) <= 65536);
  edit.ops = [{ op: "remove", id: "west" }];
  assert.ok(Buffer.byteLength(JSON.stringify(edit)) > 65536);
  assert.equal(inspect(JSON.stringify(edit), 2).error.code, "input_limit");
  edit.state = packState(snapshot);
  const edited = inspect(JSON.stringify(edit), 0).data.state;
  assert.deepEqual(edited.meshes, snapshot.meshes);
  assert.deepEqual(edited.objects, [twins.objects[1]]);

  const longId = i => String(i).padStart(64, "x");
  const position = Array(3).fill(-1.2345678e-20);
  const full = {
    id: longId(0), camera: twins.camera,
    meshes: Array.from({ length: 32 }, (_, i) => ({ id: longId(i), triangles: Array(32).fill(tiny) })),
    objects: Array.from({ length: 32 }, (_, i) => ({
      id: longId(i), mesh: longId(i),
      transform: { position, rotation_degrees: position, scale: Array(3).fill(0.0012345678) },
    })),
  };
  const restoredFull = await call("scene_create", { project_id, state: packState(full) });
  assert.deepEqual(restoredFull.structuredContent.data.state, full);
  const replay = JSON.stringify({ schema: 1, state: packState(restoredFull.structuredContent.data.state) });
  assert.ok(Buffer.byteLength(replay) <= 65536);
  assert.deepEqual(inspect(replay, 0).data.state, full);
  const previous = { project_id, scene_id: full.id, expected_revision: restoredFull.structuredContent.data.revision };
  assert.equal((await call("scene_release", previous)).structuredContent.ok, true);
  const replacement = { ...state, id: full.id, camera: { ...state.camera, fov_y_degrees: 120.000001 } };
  const updated = (await call("scene_create", { project_id, state: replacement })).structuredContent;
  assert.equal(updated.data.state.camera.fov_y_degrees, 120);
  assert.equal((await call("scene_release", previous)).structuredContent.error.code, "revision_conflict");
  assert.equal((await call("scene_release", { project_id, scene_id: full.id })).structuredContent.error.code, "revision_required");
  const current = await readScene();
  assert.equal(current.status, "stopped");
  assert.deepEqual(current.state, updated.data.state);
  assert.notEqual(current.revision, previous.expected_revision);
  assert.equal((await release(full.id)).structuredContent.ok, true);
  assert.equal((await readScene()).status, "empty");
  replacement.camera.fov_y_degrees = 120.00001;
  assert.equal((await call("scene_create", { project_id, state: replacement })).structuredContent.error.code, "invalid_camera");
  console.log("MCP OK");
} finally {
  await client.close();
  await rm(captures, { recursive: true, force: true });
}
