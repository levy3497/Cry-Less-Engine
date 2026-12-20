import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { packState } from "../benchmarks/replay.mjs";
import { linuxGpuCounters, linuxSystemMemory } from "../benchmarks/linux-metrics.mjs";

const [binary, transport, mode, backend = "vulkan", selection = "matrix", count = "100"] = process.argv.slice(2);
const cycles = Number(count);
assert.ok(binary && ["matrix", "shared32", "shared-max", "500"].includes(selection) && ["direct", "mcp"].includes(transport) && ["loaded", "live", "capture"].includes(mode)
  && Number.isInteger(cycles) && cycles > 0, "Usage: bench.mjs ENGINE direct|mcp loaded|live|capture BACKEND matrix|shared32|shared-max|500 CYCLES");
const engine = resolve(binary);
const project = resolve("examples/projects/minimal");
const fixture = JSON.parse(await readFile("examples/scenes/pyramids.json", "utf8")).state;
const powershell = script => execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", script],
  { encoding: "utf8", timeout: 10000 }).trim();

class RequestFailure extends Error {
  constructor(reply) {
    super(JSON.stringify(reply));
    this.reply = reply;
  }
}

const memory = async pid => {
  if (process.platform === "win32") {
    const basic = "$p=Get-Process -Id " + pid +
      "; $result=@{rss=$p.WorkingSet64;private=$p.PrivateMemorySize64;peak=$p.PeakWorkingSet64}";
    // PDH may have no instance when the process has already dropped its device.
    const graphics = process.env.CRYLESS_BENCH_GPU_COUNTERS === "1" ? `
      $result.gpu=@{dedicated=$null;shared=$null}
      foreach ($kind in 'dedicated','shared') {
        $samples=Get-Counter -Counter "\\GPU Process Memory(pid_${pid}_*)\\$kind Usage" -ErrorAction SilentlyContinue
        if ($samples) {
          $valid=@($samples.CounterSamples | Where-Object Status -eq 0)
          if ($valid.Count) { $result.gpu[$kind]=($valid | Measure-Object CookedValue -Sum).Sum }
        }
      }
    ` : "";
    const engines = process.env.CRYLESS_BENCH_GPU_ENGINES === "1" ? `
      $result.gpuEnginePeakPercent=$null
      $samples=Get-Counter -Counter "\\GPU Engine(pid_${pid}_*)\\Utilization Percentage" -MaxSamples 2 -ErrorAction SilentlyContinue | Select-Object -Last 1
      if ($samples) {
        $valid=@($samples.CounterSamples | Where-Object Status -eq 0)
        if ($valid.Count) { $result.gpuEnginePeakPercent=($valid | Measure-Object CookedValue -Maximum).Maximum }
      }
    ` : "";
    const system = process.env.CRYLESS_BENCH_SYSTEM_MEMORY === "1" ? `
      $memory=Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -ErrorAction SilentlyContinue
      $result.systemMemory=$null
      if ($memory) {
        $result.systemMemory=@{availableMiB=$memory.AvailableMBytes;commitPercent=$memory.PercentCommittedBytesInUse;pagesInPerSecond=$memory.PagesInputPersec}
      }
    ` : "";
    return JSON.parse(powershell([basic, graphics, engines, system, "$result | ConvertTo-Json -Compress"].join("\n")));
  }
  const status = await readFile("/proc/" + pid + "/status", "utf8");
  const metric = key => Number(status.match(new RegExp("^" + key + ":\\s+(\\d+)", "m"))?.[1]) * 1024;
  const result = { rss: metric("VmRSS"), peak: metric("VmHWM") };
  if (envFlag("SYSTEM_MEMORY")) result.systemMemory = await linuxSystemMemory();
  if (envFlag("GPU_COUNTERS") || envFlag("GPU_ENGINES")) {
    Object.assign(result, await linuxGpuCounters(pid, envFlag("GPU_ENGINES")));
  }
  return result;
};

function envFlag(name) {
  return process.env[`CRYLESS_BENCH_${name}`] === "1";
}

function scenario(objects, kind, faces) {
  const definitions = kind === "shared" ? 1 : objects;
  const state = structuredClone(fixture);
  state.meshes = Array.from({ length: definitions }, (_, i) => ({
    id: "mesh-" + i, triangles: Array.from({ length: faces }, (_, j) => fixture.meshes[0].triangles[j % 6]),
  }));
  state.objects = Array.from({ length: objects }, (_, i) => ({
    ...fixture.objects[i % 2], id: "object-" + i, mesh: "mesh-" + (kind === "copies" ? i : 0),
    transform: { ...fixture.objects[i % 2].transform, position: [(i % 8 - 3.5) * 0.4, 0, Math.floor(i / 8) * 0.42] },
  }));
  return packState(state);
}

async function connect(captures) {
  if (transport === "mcp") {
    const client = new Client({ name: "cryless-bench", version: "1.0.0" });
    const desktop = ["DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "XAUTHORITY", "VK_ICD_FILENAMES", "LP_NUM_THREADS"];
    const wire = new StdioClientTransport({ command: process.execPath,
      args: [resolve("tools/mcp/server.mjs"), engine, project, captures, backend],
      env: Object.fromEntries(desktop.filter(k => process.env[k]).map(k => [k, process.env[k]])) });
    await client.connect(wire);
    try {
      const enginePid = process.platform === "win32"
        ? Number(powershell("(Get-CimInstance Win32_Process -Filter 'ParentProcessId = " + wire.pid +
          "' | Where-Object Name -eq '" + engine.split(/[\\/]/).at(-1).replaceAll("'", "''") + "').ProcessId"))
        : Number((await readFile("/proc/" + wire.pid + "/task/" + wire.pid + "/children", "utf8")).trim());
      assert.ok(enginePid > 0, "Could not find the Rust child process");
      return { enginePid, adapterPid: wire.pid, close: () => client.close(), call: async (op, args) => {
        const result = await client.callTool({ name: op.replace(".", "_"), arguments: args });
        if (result.structuredContent?.ok === false) throw new RequestFailure(result.structuredContent);
        assert.equal(result.structuredContent?.ok, true, JSON.stringify(result));
        return [result.structuredContent.data, Buffer.byteLength(result.content[0].text), Buffer.byteLength(JSON.stringify(result))];
      } };
    } catch (error) {
      await client.close();
      throw error;
    }
  }
  const child = spawn(engine, ["session", "--project", project, "--captures", captures, "--backend", backend],
    { stdio: ["pipe", "pipe", "inherit"] });
  await once(child, "spawn");
  const exit = once(child, "exit");
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let id = 0;
  return { enginePid: child.pid, close: async () => {
    const kill = setTimeout(() => child.kill(), 5000);
    child.stdin.end();
    try { await exit; } finally { clearTimeout(kill); }
  }, call: async (op, args) => {
    const request_id = String(++id);
    const deadline = setTimeout(() => child.kill(), 65000);
    try {
      child.stdin.write(JSON.stringify({ schema: 1, request_id, op, ...args }) + "\n");
      const { value } = await lines.next();
      assert.ok(value, "Engine closed before responding to " + op);
      const reply = JSON.parse(value);
      assert.equal(reply.request_id, request_id);
      if (reply.ok === false) throw new RequestFailure(reply);
      assert.equal(reply.ok, true, value);
      return [reply.data, Buffer.byteLength(value), null];
    } finally { clearTimeout(deadline); }
  } };
}

const cases = selection === "shared32" ? [[32, "shared", 16]]
  : selection === "shared-max" ? [[32, "shared", 1024]]
  : selection === "500" ? [[1, "shared", 500]] : [
    [1, "shared", 16], ...[8, 32].flatMap(n => ["shared", "copies", "unused"].map(k => [n, k, 16])),
  ];
for (const [objects, kind, faces] of cases) {
  const state = scenario(objects, kind, faces);
  const dir = await mkdtemp(join(tmpdir(), "cryless-bench-"));
  let client;
  try {
    client = await connect(dir);
    const snapshot = async () => ({
      rust: await memory(client.enginePid), node: client.adapterPid ? await memory(client.adapterPid) : null,
    });
    const [{ project_id }] = await client.call("project.open", {});
    const before = await snapshot();
    const series = [];
    let volume;
    const checkpoints = new Set([1, 10, cycles]);
    for (let cycle = 1; cycle <= cycles; cycle++) {
      const tick = performance.now();
      const stages = {};
      const call = async (op, args, label = op) => {
        const start = performance.now();
        const [data, internal, sdk] = await client.call(op, args);
        stages[label] = { ms: performance.now() - start, internal, sdk };
        return data;
      };
      let sampleTime = 0;
      const created = await call("scene.create", { project_id, state });
      if (mode !== "loaded") {
        const run = await call("run.start", { project_id, scene_id: state.id });
        const args = { run_id: run.run_id };
        const full = await call("run.state", args, "full");
        await call("run.state", { ...args, summary: true }, "summary");
        assert.equal(run.backend.toLowerCase(), backend);
        assert.equal(full.mesh.triangles, objects * faces);
        assert.equal(full.mesh.draws_per_pass, objects + 1);
        assert.equal(full.uploads.mesh_bytes, (kind === "copies" ? objects : 1) * faces * 48);
        volume = { display: run.display, backend: run.backend, deviceType: run.device_type, uploads: full.uploads, mesh: full.mesh };
        if (mode === "capture") {
          const shot = await call("run.capture", args);
          assert.equal((await stat(join(dir, shot.path))).size, 1179663);
        }
        if (checkpoints.has(cycle)) {
          const sampleStart = performance.now();
          stages.activeMemory = await snapshot();
          sampleTime += performance.now() - sampleStart;
        }
        await call("run.stop", args);
      } else if (checkpoints.has(cycle)) {
        const sampleStart = performance.now();
        stages.activeMemory = await snapshot();
        sampleTime += performance.now() - sampleStart;
      }
      await call("scene.release", { project_id, scene_id: state.id, expected_revision: created.revision });
      const ms = performance.now() - tick - sampleTime;
      const after = checkpoints.has(cycle) ? await snapshot() : undefined;
      series.push({ cycle, ms, after, ...stages });
    }
    assert.equal((await client.call("scene.state", { project_id }))[0].status, "empty");
    let idle;
    if (mode === "live" && cycles >= 100) {
      await delay(5000);
      idle = await snapshot();
    }
    console.log(JSON.stringify({ transport, mode, objects, kind, faces, before, idle, volume, series }));
  } catch (failure) {
    const requestError = failure instanceof RequestFailure ? failure.reply.error : null;
    if (requestError?.code) console.error(`T5_REQUEST_FAILURE ${JSON.stringify({ code: requestError.code })}`);
    const runId = requestError?.code === "run_not_found" ? requestError.requested_run_id : null;
    if (client && runId) {
      const [history] = await client.call("diagnostics.list", {}).catch(() => []);
      const fault = history?.events.findLast(event => event.run_id === runId && event.op === "run" && event.code !== "capture");
      if (fault) console.error(`T5_RUN_FAULT ${JSON.stringify({ code: fault.code, stage: fault.stage, reason: fault.reason })}`);
    }
    throw failure;
  } finally {
    try { await client?.close(); }
    finally { await rm(dir, { recursive: true, force: true }); }
  }
}
