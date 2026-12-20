import assert from "node:assert/strict";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

for (const role of ["player", "evaluator", "author"]) {
  const folder = await mkdtemp(join(tmpdir(), "cryless-role-"));
  const client = new Client({ name: "role-test", version: "1" });
  try {
    await client.connect(new StdioClientTransport({
      command: process.execPath,
      args: [resolve("tools/mcp/server.mjs"), resolve(process.argv[2]),
        resolve("examples/projects/minimal"), folder, "--role", role],
    }));
    const names = new Set((await client.listTools()).tools.map(t => t.name));
    assert.ok(names.has("game_step"));
    for (const name of ["scene_batch", "scene_create", "scene_import", "scene_save", "scene_load", "scene_release", "scene_edit", "asset_inspect", "asset_list"]) {
      assert.equal(names.has(name), role === "author");
    }
    assert.equal(names.has("run_capture"), role !== "player");
    const opened = await client.callTool({ name: "project_open", arguments: {} });
    assert.equal(opened.structuredContent.ok, true);
    if (role !== "author") {
      assert.deepEqual(opened.structuredContent.data.scenes, ["it-was-right-there"]);
    }
  } finally {
    await client.close();
    await rm(folder, { recursive: true, force: true });
  }
}
console.log("MCP roles OK");
