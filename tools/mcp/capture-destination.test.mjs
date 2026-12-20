import assert from "node:assert/strict";
import { test } from "node:test";
import { mkdtemp, writeFile, readFile, unlink, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

// Opt in because this opens a real graphics window.
const options = { skip: !process.env.CRYLESS_LIVE_BINARY };
test("a failed capture destination leaves the run usable", options, () => exercise(false));
test("a failed capture preserves the commanded round and step", options, () => exercise(true));

async function exercise(commanded) {
  const root = await mkdtemp(join(tmpdir(), "cryless-destination-"));
  const destination = join(root, "captures");
  const client = new Client({ name: "destination-test", version: "1" });
  try {
    await writeFile(destination, "existing file");
    await client.connect(new StdioClientTransport({
      command: process.execPath,
      env: Object.fromEntries(["DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR",
        "XAUTHORITY", "VK_ICD_FILENAMES", "VK_DRIVER_FILES", "CRYLESS_CAPTURE_MODE"]
        .filter(key => process.env[key]).map(key => [key, process.env[key]])),
      args: [resolve("tools/mcp/server.mjs"), resolve(process.env.CRYLESS_LIVE_BINARY),
        resolve("examples/projects/minimal"), destination,
        ...(process.env.EXPECT_BACKEND ? [process.env.EXPECT_BACKEND] : [])],
    }));
    const call = async (name, args = {}) =>
      (await client.callTool({ name, arguments: args })).structuredContent;
    const { project_id } = (await call("project_open")).data;
    const fixture = commanded ? "examples/games/it-was-right-there/cena-de-referencia.json"
      : "examples/scenes/pair.json";
    const { state } = JSON.parse(await readFile(fixture, "utf8"));
    assert.equal((await call("scene_create", { project_id, state })).ok, true);
    const start = await call("run_start", { project_id, scene_id: state.id,
      ...(commanded ? { control: "commanded" } : {}) });
    assert.equal(start.ok, true, JSON.stringify(start));
    if (process.env.EXPECT_BACKEND) {
      assert.equal(start.data.backend.toLowerCase(), process.env.EXPECT_BACKEND);
    }
    const args = { run_id: start.data.run_id };
    const gameState = async () => {
      const reply = await call("game_state", args);
      assert.equal(reply.ok, true, JSON.stringify(reply));
      return reply.data;
    };
    let game;
    if (commanded) {
      const initial = await gameState();
      assert.equal(initial.control, "commanded");
      assert.ok(initial.round_id);
      const moved = await call("game_step", { ...args, round_id: initial.round_id,
        expected_step: initial.step, direction: "W", steps: 3 });
      assert.equal(moved.ok, true, JSON.stringify(moved));
      game = await gameState();
      assert.equal(game.round_id, initial.round_id);
      assert.equal(game.step, initial.step + 3);
    }
    const before = (await call("run_state", args)).data;
    assert.ok(before.state);
    assert.equal(before.status, "running");
    const failure = await call("run_capture", args);
    assert.equal(failure.ok, false);
    assert.equal(failure.error.code, "capture");
    assert.equal(failure.error.stage, "file");
    assert.equal(await readFile(destination, "utf8"), "existing file");
    const after = (await call("run_state", args)).data;
    assert.equal(after.status, "running");
    assert.deepEqual(after.state, before.state);
    if (commanded) {
      assert.deepEqual(await gameState(), game);
      const next = await call("game_step", { ...args, round_id: game.round_id,
        expected_step: game.step, direction: "W", steps: 1 });
      assert.equal(next.ok, true, JSON.stringify(next));
      const resumed = await gameState();
      assert.equal(resumed.round_id, game.round_id);
      assert.equal(resumed.step, game.step + 1);
      game = resumed;
    }
    await unlink(destination);
    const shot = await call("run_capture", args);
    assert.equal(shot.ok, true, JSON.stringify(shot));
    const ppm = await readFile(join(destination, shot.data.path));
    const header = Buffer.from("P6\n768 512\n255\n");
    assert.deepEqual(ppm.subarray(0, header.length), header);
    assert.equal(ppm.length, header.length + 768 * 512 * 3);
    assert.deepEqual(await readdir(destination), [shot.data.path]);
    if (commanded) assert.deepEqual(await gameState(), game);
    assert.equal((await call("run_stop", args)).ok, true);
  } finally {
    try {
      await client.close();
    } finally {
      await rm(root, { recursive: true, force: true });
    }
  }
}
