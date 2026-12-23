// The MCP tools and the engine session operations must stay the same set, per role.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const binary = resolve(process.argv[2]);
const project = resolve("examples/projects/switches");

// Smallest request that decodes for each operation. The ids need not exist.
const p = { project_id: "switches" }, s = { ...p, scene_id: "room" }, r = { run_id: "r" };
const step = { ...r, round_id: 1, expected_step: 0 };
const requests = {
  "project.open": {},
  "scene.import": { ...p, asset_id: "a" },
  "asset.inspect": { ...p, asset_id: "a" },
  "asset.list": p,
  "scene.batch": { ...s, expected_revision: "x" },
  "scene.page": { ...p, offset: 0, limit: 1 },
  "scene.state": p,
  "scene.load": { ...p, snapshot: "a" },
  "scene.save": { ...s, expected_revision: "x" },
  "scene.release": s,
  "scene.edit": { ...s, expected_revision: "x", ops: [] },
  "scene.create": { ...p, state: { id: "s", objects: [],
    camera: { position: [0, 0, 1], target: [0, 0, 0], fov_y_degrees: 60 } } },
  "diagnostics.list": {},
  "run.start": s,
  "project.capabilities": p,
  "game.action": { ...step, action: "a", steps: 1 },
  "game.state": r,
  "game.events": { ...r, limit: 1 },
  "game.ray": { ...r, from: [0, 0, 0], to: [1, 0, 0] },
  "game.step": { ...step, direction: "W", steps: 1 },
  "game.reset": step,
  "run.state": r,
  "run.describe": r,
  "run.capture": r,
  "run.stop": r,
};

const source = await readFile("src/session/mod.rs", "utf8");
const block = source.match(/\nenum Op \{[\s\S]*?\n\}/)?.[0];
assert.ok(block, "enum Op not found");
const declared = [...block.matchAll(/rename = "([^"]+)"/g)].map(m => m[1]);
assert.deepEqual(Object.keys(requests).sort(), declared.sort(),
  "add the new operation to this table and to server.mjs");

for (const role of ["author", "player", "evaluator"]) {
  const folder = await mkdtemp(join(tmpdir(), "cryless-parity-"));
  const client = new Client({ name: "parity-test", version: "1" });
  try {
    // Open first, so operations that read the startup scene get past their own checks.
    const input = ["project.open", ...declared].map((op, i) =>
      JSON.stringify({ ...requests[op], schema: 1, request_id: String(i), op }) + "\n").join("");
    const run = spawnSync(binary, ["session", "--project", project, "--captures", folder,
      "--role", role], { input, encoding: "utf8", timeout: 30000 });
    assert.equal(run.status, 0, run.stderr);
    const replies = run.stdout.trim().split("\n").map(line => JSON.parse(line)).slice(1);
    assert.equal(replies.length, declared.length);
    const engine = declared.filter((op, i) => {
      assert.notEqual(replies[i].error?.code, "invalid_request", `${op}: request did not decode`);
      return replies[i].error?.code !== "permission_denied";
    });
    await client.connect(new StdioClientTransport({ command: process.execPath,
      args: [resolve("tools/mcp/server.mjs"), binary, project, folder, "--role", role] }));
    const tools = (await client.listTools()).tools.map(t => t.name);
    assert.deepEqual(tools.sort(), engine.map(op => op.replace(".", "_")).sort(), role);
  } finally {
    await client.close();
    await rm(folder, { recursive: true, force: true });
  }
}
console.log("MCP parity OK");
