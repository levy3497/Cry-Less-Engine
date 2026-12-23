import { validatePpm, referencePoint } from "./ppm.mjs";
import { spawnSync } from "node:child_process";
import { packState } from "../benchmarks/replay.mjs";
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
  const transport = new StdioClientTransport({
    command: process.execPath,
    // The SDK's default environment omits desktop sockets and Vulkan selection.
    env: Object.fromEntries(["DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR",
      "XAUTHORITY", "VK_ICD_FILENAMES", "LP_NUM_THREADS", "CRYLESS_CAPTURE_MODE"]
      .filter(key => process.env[key]).map(key => [key, process.env[key]])),
    args: [resolve("tools/mcp/server.mjs"), resolve(process.argv[2]),
      resolve("examples/projects/minimal"), captures, ...(process.env.EXPECT_BACKEND ? [process.env.EXPECT_BACKEND] : [])],
  });
  await client.connect(transport);
  const toolNames = (await client.listTools()).tools.map(({ name }) => name);
  for (const name of ["scene_edit", "game_state", "game_step", "game_reset"]) {
    assert.ok(toolNames.includes(name), name);
  }

  // Drop an actual reply after the SDK transport receives it. Match the
  // mutation by op so startup messages and recovery queries still reach the client.
  const onmessage = transport.onmessage;
  let dropOp;
  transport.onmessage = message => {
    if (dropOp && message.result?.structuredContent?.op === dropOp) {
      dropOp = undefined;
      return;
    }
    onmessage(message);
  };
  const loseReply = async (name, args) => {
    dropOp = name.replace("_", ".");
    await assert.rejects(
      client.callTool({ name, arguments: args }, undefined, { timeout: 1200 }), /timed out/i,
    );
    assert.equal(dropOp, undefined, "the mutation produced a reply that the client did not receive");
  };
  assert.equal((await call("project_open", { path: ".." })).isError, true);
  const { project_id } = (await call("project_open")).structuredContent.data;
  for (const { args, ok } of JSON.parse(await readFile("tests/parity.json", "utf8"))) {
    const reply = await call("diagnostics_list", args);
    assert.equal(!reply.isError, ok, JSON.stringify(args));
    if (ok) assert.ok(Array.isArray(reply.structuredContent.data.events));
    else if (reply.structuredContent) {
      const { code, cause, action } = reply.structuredContent.error;
      assert.ok(code && cause && action);
    } else assert.ok(reply.content[0].text);
  }
  // Replies omit default values (ADR 0042), so expected scenes do too.
  function short(objects) {
    for (const { transform } of objects) {
      for (const [key, value] of [["position", 0], ["rotation_degrees", 0], ["scale", 1]]) {
        if (transform[key]?.every(x => Object.is(x, value))) delete transform[key];
      }
    }
  }
  const { state } = JSON.parse(await readFile("examples/scenes/pair.json", "utf8"));
  {
    const layer = { type: "rect", space: "uv", min: [0, 0], max: [1, 1], rgb: [50, 80, 140] };
    const withMaterial = {
      ...state,
      environment: {
        floor: false,
        palette: { paint: { rgb: [0, 0, 0], cast: true, receive: true, layers: [layer] } },
        assignments: { [state.objects[0].id]: "paint" },
      },
    };
    const created = (await call("scene_create", { project_id, state: withMaterial })).structuredContent;
    assert.equal(created.ok, true, JSON.stringify(created.error));
    const serialized = created.data.state.environment.palette.paint.layers[0];
    assert.equal(serialized.clip, null);
    assert.equal(serialized.gradient_to, null);
    const released = (await call("scene_release", { project_id, scene_id: state.id, expected_revision: created.data.revision })).structuredContent;
    assert.equal(released.ok, true, JSON.stringify(released.error));
    const replayed = (await call("scene_create", { project_id, state: created.data.state })).structuredContent;
    assert.equal(replayed.ok, true, JSON.stringify(replayed.error));
    assert.deepEqual(replayed.data.state, created.data.state);
    await call("scene_release", { project_id, scene_id: state.id, expected_revision: replayed.data.revision });
  }
  {
    const many = Array.from({ length: 100 }, (_, i) => ({ ...state.objects[0], id: "slot" + i }));
    const faceData = [[[0,0,0],[1,0,0],[0,1,0]]];
    const meshes = many.map(({ id }) => ({ id, triangles: faceData }));
    const scene = { project_id, scene_id: state.id };
    const created = (await call("scene_create", {
      project_id, state: { ...state, objects: many, meshes },
    })).structuredContent;
    assert.equal(created.data.state.objects.length, 100);
    let revision = created.data.revision;
    const append = async args => {
      const r = (await call("scene_batch", { ...scene, expected_revision: revision, ...args })).structuredContent;
      assert.equal(r.ok, true, JSON.stringify(r.error));
      revision = r.data.revision;
      return r.data;
    };
    await append({ extend: true, meshes: [{ id: "slot0", triangles: Array(1100).fill(faceData[0]) }] });
    const meshPage = await call("scene_page", { project_id, offset: 1100, limit: 1, mesh: "slot0", expected_revision: revision });
    assert.deepEqual(meshPage.structuredContent.data.triangles, faceData);
    for (let i = 1; i <= 10; i++) {
      await append({ objects: many.map(o => ({ ...o, id: o.id + "_" + i, mesh: "slot0" })) });
    }
    const summary = (await call("scene_state", { project_id })).structuredContent.data;
    assert.equal(summary.paged, true);
    assert.equal(summary.object_count, 1100);
    assert.equal(summary.state, undefined);
    const page = (await call("scene_page", { project_id, offset: 1099, limit: 10, expected_revision: revision })).structuredContent.data;
    assert.equal(page.objects[0].id, "slot99_10");
    assert.equal(page.next, null);
    const trimmed = await append({ keep_objects: 100, keep_meshes: 0 });
    assert.equal(trimmed.objects, 100);
    assert.equal(trimmed.meshes, 0);
    await call("scene_release", { ...scene, expected_revision: revision });
  }
  assert.equal((await call("scene_create", { project_id, state })).structuredContent.ok, true);
  const bad = await call("run_start", { project_id, scene_id: "missing" });
  assert.equal(bad.isError, true);
  assert.equal(bad.structuredContent.error.scene_id, "missing");
  const history = (await call("diagnostics_list")).structuredContent.data.events;
  assert.equal(history.at(-1).request_id, bad.structuredContent.request_id);
  const startArgs = { project_id, scene_id: state.id };
  const beforeStart = (await call("scene_state", { project_id })).structuredContent.data;
  for (const dims of [{ width: 641 }, { width: 1920, height: 1081 }]) {
    const rejected = await call("run_start", { ...startArgs, ...dims });
    assert.equal(rejected.structuredContent.error.code, "invalid_config");
  }
  for (const width of [0, -1, 641.5, 4097, null, "641"]) {
    assert.equal((await call("run_start", { ...startArgs, width, height: 480 })).isError, true);
  }
  assert.deepEqual((await call("scene_state", { project_id })).structuredContent.data, beforeStart);
  if (process.argv.includes("--live")) {
    const start = await call("run_start", { project_id, scene_id: state.id });
    assert.equal(start.structuredContent?.ok, true, start.content[0].text);
    const run = start.structuredContent.data;
    const args = { run_id: run.run_id };
    console.log(run.display, run.backend, run.adapter);
    if (process.env.EXPECT_DISPLAY) assert.equal(run.display, process.env.EXPECT_DISPLAY);
    if (process.env.EXPECT_BACKEND) assert.equal(run.backend.toLowerCase(), process.env.EXPECT_BACKEND);
    const shot = (await call("run_capture", args)).structuredContent.data;
    validatePpm(await readFile(join(captures, shot.path)), shot, run);
    assert.ok((await call("run_state", args)).structuredContent.data.frame >= shot.frame);
    assert.equal((await call("run_stop", args)).structuredContent.ok, true);

    const custom = (await call("run_start", { ...startArgs, width: 641, height: 480 })).structuredContent;
    assert.equal(custom.ok, true, JSON.stringify(custom.error));
    const customRun = custom.data;
    const capture = (await call("run_capture", { run_id: customRun.run_id })).structuredContent.data;
    const ppm = await readFile(join(captures, capture.path));
    validatePpm(ppm, capture, customRun, [641, 480]);
    assert.equal((await call("run_stop", { run_id: customRun.run_id })).structuredContent.ok, true);
  }
  const readScene = async () => (await call("scene_state", { project_id })).structuredContent.data;
  const release = async scene_id => call("scene_release", {
    project_id, scene_id, expected_revision: (await readScene()).revision,
  });
  const assets = async () => (await call("asset_list", { project_id })).structuredContent.data.assets;
  assert.equal((await release(state.id)).structuredContent.ok, true);
  const twins = JSON.parse(await readFile("examples/scenes/pyramids.json", "utf8")).state;
  // The size fixtures below are measured without the panel declaration.
  for (const object of twins.objects) delete object.material;
  short(twins.objects);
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
      const offset = validatePpm(ppm, shot, start.structuredContent.data);
      const red = x => { const [px, py] = referencePoint(x, 270, shot.width, shot.height); return ppm[offset + 3 * (py * shot.width + px)]; };
      assert.ok(red(240) > 160 && red(384) < 100 && red(500) > 160);
      const report = (await call("run_state", { run_id })).structuredContent.data;
      assert.deepEqual(start.structuredContent.data.state, twins);
      assert.deepEqual(report.state, twins);
      assert.deepEqual(report.camera, { ...twins.camera, projection: "perspective" });
      assert.equal(report.mesh.triangles, 12);
      assert.deepEqual(report.uploads, { mesh_bytes: 288, uniform_bytes: 160, uniform_writes: 1 });
      assert.equal((await call("run_stop", { run_id })).structuredContent.ok, true);
      assert.deepEqual(await assets(), [loaded]);
    }
  }
  const revision = (await readScene()).revision;
  const editArgs = { project_id, scene_id: twins.id, expected_revision: revision };
  const editScene = (args, ops) => call("scene_edit", { ...args, ops });
  const rejectedEdit = await editScene(editArgs, [{ op: "remove", id: "west" }, { op: "remove", id: "missing" }]);
  assert.equal(rejectedEdit.structuredContent?.error.operation_index, 1);
  assert.deepEqual(await assets(), [loaded]);
  assert.equal((await readScene()).revision, revision);
  // Discard the mutation response. Recover the revision and validate before issuing another edit.
  await loseReply("scene_edit", { ...editArgs, ops: [{ op: "remove", id: "west" }] });
  const editedScene = await readScene();
  assert.notEqual(editedScene.revision, revision);
  assert.deepEqual(editedScene.state.meshes, twins.meshes);
  assert.deepEqual(await assets(), [{ ...loaded, references: 1 }]);
  assert.equal((await editScene(editArgs, [{ op: "remove", id: "east" }])).structuredContent.error.code, "revision_conflict");
  if (process.argv.includes("--live")) {
    const restarted = (await call("run_start", { project_id, scene_id: twins.id })).structuredContent.data;
    assert.deepEqual(restarted.state, editedScene.state);
    assert.equal((await editScene({ ...editArgs, expected_revision: editedScene.revision },
      [{ op: "remove", id: "east" }])).structuredContent.error.code, "already_running");
    assert.equal((await call("run_stop", { run_id: restarted.run_id })).structuredContent.ok, true);
  }
  const unreferenced = await editScene({ ...editArgs, expected_revision: editedScene.revision },
    [{ op: "remove", id: "east" }]);
  assert.equal(unreferenced.structuredContent.ok, true);
  assert.deepEqual(unreferenced.structuredContent.data.removed, ["east"]);
  assert.deepEqual((await readScene()).state.meshes, twins.meshes);
  assert.deepEqual(await assets(), [{ ...loaded, references: 0 }]);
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
  // The long ID keeps the snapshot just under the limit now that defaults are omitted.
  twins.id = twins.id.padEnd(64, "x");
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
  const solar = JSON.parse(await readFile("examples/scenes/solar.json", "utf8")).state;
  solar.sun.shadows = true;
  const invalidSun = { ...solar, sun: { ...solar.sun, direction: [0, 0, 0] } };
  assert.equal((await call("scene_create", { project_id, state: invalidSun })).structuredContent.error.code, "invalid_sun");
  assert.ok((await call("scene_create", { project_id, state: solar })).structuredContent.ok);
  assert.deepEqual((await readScene()).state.sun, solar.sun);
  assert.ok((await release(solar.id)).structuredContent.ok);
  const pairFixture = JSON.parse(await readFile("examples/scenes/pair.json", "utf8"));
  const finish = rgb => ({ rgb });
  const materialScene = { ...pairFixture.state, id: "material-test",
    objects: [{ ...pairFixture.state.objects[0] }, { ...pairFixture.ops[0].object }],
    environment: { floor: true, palette: { wall: finish([56, 74, 102]), mark: { ...finish([5, 125, 26]), unlit: true } },
      assignments: { [pairFixture.state.objects[0].id]: "wall", [pairFixture.ops[0].object.id]: "mark" } } };
  short(materialScene.objects);
  const materials = await call("scene_create", { project_id, state: materialScene });
  assert.equal(materials.structuredContent?.ok, true, materials.content[0].text);
  assert.deepEqual((await readScene()).state, materialScene);
  if (process.argv.includes("--live")) {
    const started = await call("run_start", { project_id, scene_id: materialScene.id });
    assert.equal(started.structuredContent?.ok, true, started.content[0].text);
    const run = started.structuredContent.data;
    assert.equal(run.uploads.uniform_bytes, 160);
    assert.equal(run.uploads.mesh_bytes, 0);
    const shot = (await call("run_capture", { run_id: run.run_id })).structuredContent.data;
    const pixels = await readFile(join(captures, shot.path));
    const offset = validatePpm(pixels, shot, run);
    const pixel = (x, y) => {
      const [px, py] = referencePoint(x, y, shot.width, shot.height);
      const index = offset + 3 * (shot.width * py + px);
      return pixels.subarray(index, index + 3);
    };
    const [wallR, , wallB] = pixel(220, 270);
    const [goalR, goalG, goalB] = pixel(480, 330);
    assert.ok(wallB > wallR + 20, "the wall finish is blue");
    assert.ok(goalG > goalR + 50 && goalG > goalB + 50, "the mark finish is green");
    assert.equal((await call("run_stop", { run_id: run.run_id })).structuredContent.ok, true);
  }
  assert.equal((await release(materialScene.id)).structuredContent.ok, true);
  if (process.argv.includes("--live")) {
    // A whole round in a window: the description and the pixels must agree.
    const level = JSON.parse(await readFile("examples/projects/reach/scene-room.json", "utf8")).state;
    const data = async (name, args) => {
      const reply = await call(name, args);
      assert.equal(reply.structuredContent?.ok, true, reply.content[0].text);
      return reply.structuredContent.data;
    };
    const scene = await data("scene_create", { project_id, state: level });
    const start = await data("run_start", { project_id, scene_id: level.id, control: "commanded" });
    const { run_id, display, backend } = start;
    const gameState = () => data("game_state", { run_id });
    const snapshot = async () => {
      const game = await gameState();
      const seen = await data("run_describe", { run_id });
      const shot = await data("run_capture", { run_id });
      assert.deepEqual(await gameState(), game);
      const pixels = await readFile(join(captures, shot.path));
      const offset = validatePpm(pixels, shot, start);
      const [x, y, width, height] = seen.objects.find(o => o.id === "actor").rect;
      const at = offset + 3 * (shot.width * Math.round(y + height / 2) + Math.round(x + width / 2));
      const [r, g, b] = pixels.subarray(at, at + 3);
      assert.ok(r > g + 40 && r > b + 40, "the actor is drawn where it is described");
      return { game, seen, image: pixels.subarray(offset) };
    };
    const initial = await snapshot();
    const step = async (direction, steps) => {
      const game = await gameState();
      return { run_id, round_id: game.round_id, expected_step: game.step, direction, steps };
    };
    const first = await step("D", 108);
    assert.equal((await call("game_step", { ...first, direction: "N" })).isError, true);
    assert.equal((await call("game_step", { ...first, steps: 0 })).isError, true);
    assert.equal((await call("game_step", { ...first, run_id: "stale" })).structuredContent.error.code, "run_not_found");
    await loseReply("game_step", first);
    assert.equal((await gameState()).step, 108);
    assert.equal((await call("game_step", first)).structuredContent.error.code, "game_conflict");
    await data("game_step", await step("W", 52));
    const arrived = await gameState();
    await data("game_action", { run_id, round_id: arrived.round_id, expected_step: arrived.step,
      action: "arrive", steps: 1 });
    const won = await snapshot();
    assert.equal(won.game.outcome, "success");
    assert.notDeepEqual(won.image, initial.image);
    assert.equal((await call("game_step", await step("neutral", 1))).structuredContent.error.code,
      "game_finished");
    const { round_id, step: at } = won.game;
    await loseReply("game_reset", { run_id, round_id, expected_step: at });
    const again = await snapshot();
    assert.notEqual(again.game.round_id, initial.game.round_id);
    // Progress survives the reset: only the saved line is new on screen.
    const [x, y, width, height] = again.seen.texts.find(t => t.text === "Você já chegou lá antes.").rect;
    const blank = image => {
      const copy = Buffer.from(image);
      // The shadow reaches one font pixel past the line.
      for (let row = y; row < y + height + 4; row++) copy.fill(0, 3 * (768 * row + x), 3 * (768 * row + x + width + 4));
      return copy;
    };
    assert.ok(!again.image.equals(initial.image));
    assert.ok(blank(again.image).equals(blank(initial.image)));
    assert.deepEqual((await readScene()).state, scene.state);
    assert.equal((await readScene()).revision, scene.revision);
    await data("run_stop", { run_id });
    assert.equal((await call("game_state", { run_id })).structuredContent.error.code, "run_not_found");
    await release(level.id);
    console.log("Reach live OK", display, backend);
  }
  console.log("MCP OK");
} finally {
  await client.close();
  await rm(captures, { recursive: true, force: true });
}
