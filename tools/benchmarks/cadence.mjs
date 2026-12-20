import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { mkdtemp, readFile, rm, stat } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { setTimeout as delay } from 'node:timers/promises';
import { packState } from './replay.mjs';

const [binary, backend, load, mode = 'cadence', windowCount = '20'] = process.argv.slice(2);
assert.ok(binary && ['vulkan', 'dx12'].includes(backend) && ['shared32', 'shared-max'].includes(load),
  'Usage: node tools/benchmarks/cadence.mjs ENGINE vulkan|dx12 shared32|shared-max');
assert.ok(['cadence', 'capture'].includes(mode));
const windows = Number(windowCount);
assert.ok(Number.isInteger(windows) && windows >= 1 && windows <= 600, 'window count must be an integer from 1 to 600');
const faces = load === 'shared32' ? 16 : 1024;
const fixture = JSON.parse(await readFile('examples/scenes/pyramids.json', 'utf8')).state;
const state = structuredClone(fixture);
state.meshes = [{ id: 'mesh-0', triangles: Array.from({ length: faces }, (_, i) => fixture.meshes[0].triangles[i % 6]) }];
state.objects = Array.from({ length: 32 }, (_, i) => ({ ...fixture.objects[i % 2], id: 'object-' + i, mesh: 'mesh-0',
  transform: { ...fixture.objects[i % 2].transform, position: [(i % 8 - 3.5) * 0.4, 0, Math.floor(i / 8) * 0.42] } }));
const packed = packState(state);
const dir = await mkdtemp(join(tmpdir(), 'cryless-cadence-'));
const child = spawn(resolve(binary), ['session', '--project', resolve('examples/projects/minimal'), '--captures', dir, '--backend', backend], { stdio: ['pipe', 'pipe', 'inherit'] });
const exit = once(child, 'exit');
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
let id = 0;
let report;
async function call(op, args = {}) {
  const request_id = String(++id);
  const watchdog = setTimeout(() => child.kill(), 65000);
  try {
    const begin = performance.now();
    child.stdin.write(JSON.stringify({ schema: 1, request_id, op, ...args }) + '\n');
    const { value } = await lines.next();
    const end = performance.now();
    assert.ok(value, `Engine closed during ${op}`);
    const reply = JSON.parse(value);
    assert.equal(reply.request_id, request_id);
    if (!reply.ok && reply.error?.code === 'run_not_found') {
      try { console.error('Run diagnostics:', JSON.stringify((await call('diagnostics.list')).data)); }
      catch (err) { console.error('Could not retrieve run diagnostics:', err.message); }
    }
    assert.equal(reply.ok, true, value);
    return { data: reply.data, begin, end };
  } finally { clearTimeout(watchdog); }
}
try {
  const { data: { project_id } } = await call('project.open');
  const { data: created } = await call('scene.create', { project_id, state: packed });
  const start = await call('run.start', { project_id, scene_id: packed.id });
  const run = start.data;
  assert.equal(run.backend.toLowerCase(), backend);
  const args = { run_id: run.run_id };
  const full = await call('run.state', args);
  assert.equal(full.data.mesh.triangles, faces * 32);
  assert.equal(full.data.mesh.draws_per_pass, 33);
  assert.equal(full.data.uploads.mesh_bytes, faces * 48);
  const warmupStart = performance.now();
  let warmed;
  do {
    await delay(250);
    warmed = await call('run.state', { ...args, summary: true });
    assert.ok(performance.now() - warmupStart < 60000, 'warmup did not reach 120 frames');
  } while (performance.now() - warmupStart < 3000 || warmed.data.frame < 120);
  const warmupMs = performance.now() - warmupStart;
  const samples = [];
  for (let i = 0; i <= windows; i++) {
    if (i) await delay(1000);
    const sample = await call('run.state', { ...args, summary: true });
    assert.ok(Number.isSafeInteger(sample.data.frame) && sample.data.frame >= 0);
    if (samples.length) assert.ok(sample.data.frame >= samples.at(-1).frame, 'frame counter went backwards');
    samples.push({ frame: sample.data.frame, begin: sample.begin, end: sample.end });
  }
  const captures = [];
  if (mode === 'capture') {
    for (let i = 0; i < 21; i++) {
      const shot = await call('run.capture', args);
      assert.equal((await stat(join(dir, shot.data.path))).size, 1179663);
      captures.push({ frame: shot.data.frame, ms: shot.end - shot.begin });
    }
  }
  const stop = await call('run.stop', args);
  await call('scene.release', { project_id, scene_id: packed.id, expected_revision: created.revision });
  report = { backend: run.backend, display: run.display, adapter: run.adapter, deviceType: run.device_type,
    binary_sha256: createHash('sha256').update(await readFile(resolve(binary))).digest('hex'),
    stage_profile: process.env.CRYLESS_STAGE_PROFILE ?? null,
    capture_mode_requested: process.env.CRYLESS_CAPTURE_MODE ?? null,
    warmup_frame: warmed.data.frame, warmup_ms: warmupMs,
    load, mode, width: 768, height: 512, triangles: faces * 32, mesh: full.data.mesh, uploads: full.data.uploads, captures,
    start_ms: start.end - start.begin, stop_ms: stop.end - stop.begin, samples };
} finally {
  const watchdog = setTimeout(() => child.kill(), 5000);
  child.stdin.end();
  try {
    const [code, signal] = await exit;
    assert.equal(code, 0, `engine exit code ${code}, signal ${signal}`);
  } finally { clearTimeout(watchdog); await rm(dir, { recursive: true, force: true }); }
}
console.log(JSON.stringify(report));
