import assert from "node:assert/strict";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

for (const project of ["minimal", "switches", "systems"]) for (const role of ["player", "evaluator", "author"]) {
  const folder = await mkdtemp(join(tmpdir(), "cryless-role-"));
  const client = new Client({ name: "role-test", version: "1" });
  try {
    await client.connect(new StdioClientTransport({
      command: process.execPath,
      args: [resolve("tools/mcp/server.mjs"), resolve(process.argv[2]),
        resolve("examples/projects", project), folder, "--role", role],
    }));
    const names = new Set((await client.listTools()).tools.map(t => t.name));
    assert.ok(names.has("game_step"));
    assert.ok(names.has("game_events"));
    assert.ok(names.has("game_ray"));
    for (const name of ["scene_batch", "scene_create", "scene_import", "scene_save", "scene_load", "scene_release", "scene_edit", "asset_inspect", "asset_list"]) {
      assert.equal(names.has(name), role === "author");
    }
    assert.equal(names.has("run_capture"), role !== "player");
    const opened = await client.callTool({ name: "project_open", arguments: {} });
    assert.equal(opened.structuredContent.ok, true);
    if (project === "switches") {
      const call = async (name, args) => {
        const reply = await client.callTool({ name, arguments: args });
        assert.ok(reply.structuredContent?.ok, reply.content[0].text);
        return reply.structuredContent.data;
      };
      const caps = await call("project_capabilities", { project_id: project });
      assert.deepEqual(caps.actions, ["open", "select", "wait"]);
      const {run_id} = await call("run_start", {project_id:project, scene_id:"room",
        control:"commanded", headless:true});
      const selected = await call("game_action", {run_id, action:"select",
        steps:1, expected_step:0, round_id:1});
      assert.deepEqual(selected.signals, ["pad"]);
      assert.deepEqual(selected.materials, {west:"selected"});
      const page = await call("game_events", {run_id, limit:128});
      assert.deepEqual(page.events.map(e=>e.kind), ["input_action","signal"]);
      assert.deepEqual(await call("game_events", {run_id, limit:128}), page);
      assert.deepEqual((await call("game_events", {run_id, cursor:page.next, limit:128})).events, []);
      await call("run_stop", {run_id});
    } else if (project === "systems") {
      const call=async(name,args)=>{
        const reply=await client.callTool({name,arguments:args});
        assert.ok(reply.structuredContent?.ok,reply.content[0].text);return reply.structuredContent.data;
      };
      assert.deepEqual((await call("project_capabilities",{project_id:project})).inputs,["game.action","game.step"]);
      const {run_id}=await call("run_start",{project_id:project,scene_id:"room",control:"commanded",headless:true});
      await call("game_step",{run_id,round_id:1,expected_step:0,direction:"D",steps:60});
      const action=await call("game_action",{run_id,round_id:1,expected_step:60,action:"interact",steps:60});
      assert.equal(action.outcome,"duration");assert.equal(action.step,120);
      const seen=await call("run_describe",{run_id});
      assert.equal(seen.step,120);assert.ok(seen.objects.some(o=>o.id==="actor"&&o.rect));
      assert.equal((await call("run_describe",{run_id,changes:true})).total,0);
      await call("run_stop",{run_id});
    } else if (role !== "author") {
      assert.deepEqual(opened.structuredContent.data.scenes, []);
    }
  } finally {
    await client.close();
    await rm(folder, { recursive: true, force: true });
  }
}
console.log("MCP roles OK");
