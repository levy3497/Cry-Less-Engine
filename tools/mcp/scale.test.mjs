// Opt-in desktop check for progressive loading through the public MCP adapter.
import assert from "node:assert/strict";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const [binary, backend] = process.argv.slice(2);
assert.ok(binary && ["dx12", "vulkan"].includes(backend));
const root = await mkdtemp(join(tmpdir(), "cle-scale-"));
const client = new Client({ name: "scene-scale", version: "1" });
const request = async (name, args) => {
  const reply = await client.callTool({ name, arguments: args });
  assert.ok(reply.structuredContent?.ok, reply.content[0].text.slice(0, 300));
  return reply.structuredContent.data;
};

try {
  await writeFile(join(root, "cryless.json"), JSON.stringify({ schema: 1, id: "scale" }));
  const env = Object.fromEntries(["DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR",
    "XAUTHORITY", "VK_ICD_FILENAMES", "CRYLESS_SCENE_MIB", "CRYLESS_TRIANGLES"]
    .filter(k => process.env[k]).map(k => [k, process.env[k]]));
  await client.connect(new StdioClientTransport({
    command: process.execPath, env,
    args: [resolve("tools/mcp/server.mjs"), resolve(binary), root, join(root, "shots"), backend],
  }));
  const { project_id } = await request("project_open", {});
  const scene = { project_id, scene_id: "grid" };
  const state = {
    id: scene.scene_id, camera: { position: [0, 0, 12], target: [0, 0, 0], fov_y_degrees: 55 },
    meshes: [{ id: "tile", triangles: [[[-1,-1,0],[1,-1,0],[0,1,0]]] }], objects: [],
  };
  let { revision } = await request("scene_create", { project_id, state });
  for (let start = 0; start < 100000; start += 250) {
    const objects = Array.from({ length: 250 }, (_, i) => {
      const n = start + i;
      const position = [(n % 400 - 200) / 32, (Math.floor(n / 400) - 125) / 32, 0];
      return { id: "o" + n, mesh: "tile", transform: {
        position, rotation_degrees: [0, 0, 0], scale: [.012, .012, .012],
      }};
    });
    const batch = await request("scene_batch", { ...scene, expected_revision: revision, objects });
    assert.equal(batch.objects, start + objects.length);
    revision = batch.revision;
  }
  const run = await request("run_start", { ...scene, control: "commanded",
    walk: { object: "o99999", speed_mm_s: 1000 } });
  assert.equal(run.visibility.submitted, 100000);
  assert.equal(run.paged, true);
  const run_id = run.run_id;
  await request("game_step", { run_id, round_id: 1, expected_step: 0, direction: "A", steps: 60 });
  const page = { project_id, expected_revision: revision, offset: 99999, limit: 1 };
  const live = await request("scene_page", { ...page, run_id });
  const original = await request("scene_page", page);
  assert.equal(live.objects[0].id, "o99999");
  assert.equal(live.objects[0].transform.position[0], original.objects[0].transform.position[0] - 1);
  await request("run_capture", { run_id });
  await request("run_stop", { run_id });
  console.log("100000 MCP instances OK", backend);
} finally {
  await client.close();
  await rm(root, { recursive: true, force: true });
}
