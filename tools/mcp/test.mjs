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
      resolve("examples/projects/minimal"), captures],
  }));
  assert.equal((await client.listTools()).tools.length, 7);
  assert.equal((await call("project_open", { path: ".." })).isError, true);
  const { project_id } = (await call("project_open")).structuredContent.data;
  const { state } = JSON.parse(await readFile("examples/scenes/pair.json", "utf8"));
  assert.equal((await call("scene_create", { project_id, state })).structuredContent.ok, true);
  const bad = await call("run_start", { project_id, scene_id: "missing" });
  assert.equal(bad.isError, true);
  const history = (await call("diagnostics_list")).structuredContent.data.events;
  assert.equal(history.at(-1).request_id, bad.structuredContent.request_id);
  if (process.argv.includes("--live")) {
    const start = await call("run_start", { project_id, scene_id: state.id });
    assert.equal(start.structuredContent?.ok, true, start.content[0].text);
    const run = start.structuredContent.data;
    const args = { run_id: run.run_id };
    console.log(run.display, run.backend, run.adapter);
    if (process.env.EXPECT_DISPLAY) assert.equal(run.display, process.env.EXPECT_DISPLAY);
    const shot = (await call("run_capture", args)).structuredContent.data;
    assert.equal((await readFile(join(captures, shot.path))).length, 1179663);
    assert.ok((await call("run_state", args)).structuredContent.data.frame >= shot.frame);
    assert.equal((await call("run_stop", args)).structuredContent.ok, true);
  }
  console.log("MCP OK");
} finally {
  await client.close();
  await rm(captures, { recursive: true, force: true });
}
