import assert from "node:assert/strict";
import { test } from "node:test";
import { mkdtemp, writeFile, readFile, unlink, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

// Opt in because this opens a real graphics window.
test("a failed capture destination leaves the run usable", {
  skip: !process.env.CRYLESS_LIVE_BINARY,
}, async () => {
  const root = await mkdtemp(join(tmpdir(), "cryless-destination-"));
  const destination = join(root, "captures");
  const client = new Client({ name: "destination-test", version: "1" });
  try {
    await writeFile(destination, "existing file");
    await client.connect(new StdioClientTransport({
      command: process.execPath,
      args: [resolve("tools/mcp/server.mjs"), resolve(process.env.CRYLESS_LIVE_BINARY),
        resolve("examples/projects/minimal"), destination,
        ...(process.env.EXPECT_BACKEND ? [process.env.EXPECT_BACKEND] : [])],
    }));
    const call = async (name, args = {}) =>
      (await client.callTool({ name, arguments: args })).structuredContent;
    const { project_id } = (await call("project_open")).data;
    const { state } = JSON.parse(await readFile("examples/scenes/pair.json", "utf8"));
    assert.equal((await call("scene_create", { project_id, state })).ok, true);
    const start = await call("run_start", { project_id, scene_id: state.id });
    assert.equal(start.ok, true, JSON.stringify(start));
    if (process.env.EXPECT_BACKEND) {
      assert.equal(start.data.backend.toLowerCase(), process.env.EXPECT_BACKEND);
    }
    const args = { run_id: start.data.run_id };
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
    await unlink(destination);
    const shot = await call("run_capture", args);
    assert.equal(shot.ok, true, JSON.stringify(shot));
    const ppm = await readFile(join(destination, shot.data.path));
    const header = Buffer.from("P6\n768 512\n255\n");
    assert.deepEqual(ppm.subarray(0, header.length), header);
    assert.equal(ppm.length, header.length + 768 * 512 * 3);
    assert.deepEqual(await readdir(destination), [shot.data.path]);
    assert.equal((await call("run_stop", args)).ok, true);
  } finally {
    try {
      await client.close();
    } finally {
      await rm(root, { recursive: true, force: true });
    }
  }
});
