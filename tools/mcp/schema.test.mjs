// Keeps the published schema, the example scenes and the agent guide in step
// with the engine. `--write` regenerates the schema file.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { z } from "zod";
import { sceneFile } from "./schema.mjs";

const root = fileURLToPath(new URL("../..", import.meta.url));
const published = join(root, "docs/referencia/cena.schema.json");
const current = JSON.stringify(z.toJSONSchema(sceneFile, { reused: "ref" }), null, 1) + "\n";
if (process.argv.includes("--write")) writeFileSync(published, current);
assert.equal(readFileSync(published, "utf8").replaceAll("\r\n", "\n"), current,
  "Run node tools/mcp/schema.test.mjs --write");

const projects = join(root, "examples/projects");
for (const project of readdirSync(projects)) {
  for (const file of readdirSync(join(projects, project)).filter(f => /^scene-.*\.json$/.test(f))) {
    const result = sceneFile.safeParse(JSON.parse(readFileSync(join(projects, project, file), "utf8")));
    assert.ok(result.success, `${project}/${file}: ${result.error?.message}`);
  }
}

// The complete example of the guide must open in the engine as written.
const guide = readFileSync(join(root, "docs/guias/agentes.md"), "utf8");
const blocks = [...guide.matchAll(/```json\r?\n([\s\S]*?)```/g)].map(m => m[1]);
const [manifest, scene] = blocks;
sceneFile.parse(JSON.parse(scene));
const engine = process.argv[2];
if (engine && engine !== "--write") {
  const dir = mkdtempSync(join(tmpdir(), "cryless-guide-"));
  writeFileSync(join(dir, "cryless.json"), manifest);
  writeFileSync(join(dir, "scene-main.json"), scene);
  const output = execFileSync(engine, ["session", "--project", dir, "--captures", mkdtempSync(join(tmpdir(), "cryless-shots-"))],
    { input: '{"schema":1,"request_id":"1","op":"project.open"}\n', encoding: "utf8" });
  const reply = JSON.parse(output.split("\n")[0]);
  assert.ok(reply.ok, output);
  assert.deepEqual(reply.data.scenes, ["main"]);
}
console.log("Scene schema and guide OK");
