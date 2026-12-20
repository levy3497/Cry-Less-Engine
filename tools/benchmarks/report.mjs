import { spawnSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { parseArgs } from "node:util";

const { values, positionals } = parseArgs({ allowPositionals: true, options: {
  backend: { type: "string", default: "vulkan" },
  environment: { type: "string", default: "unknown" },
  compare: { type: "boolean" },
  help: { type: "boolean" },
} });

const usage = `node tools/benchmarks/report.mjs --environment native|virtual [--backend vulkan|dx12]
node tools/benchmarks/report.mjs --compare REPORT.json [REPORT.json ...]`;
const numeric = value => Number.isFinite(value) && value >= 0 ? value : null;
const allowed = (value, choices) => choices.includes(value) ? value : "unknown";
const reportableErrors = ["run_not_found", "capture", "surface", "device", "adapter", "display", "window", "interrupted", "gpu"];

function stats(values) {
  const sorted = values.map(numeric).filter(value => value !== null).sort((a, b) => a - b);
  if (!sorted.length) return null;
  const mid = Math.floor(sorted.length / 2);
  return { min: sorted[0], median: sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2, max: sorted.at(-1) };
}

function snapshot(memory) {
  return {
    rssBytes: numeric(memory?.rss),
    privateBytes: numeric(memory?.private),
    availableSystemMiB: numeric(memory?.systemMemory?.availableMiB),
    systemCommitPercent: numeric(memory?.systemMemory?.commitPercent),
    pagesInPerSecond: numeric(memory?.systemMemory?.pagesInPerSecond),
    busiestGpuEnginePercent: numeric(memory?.gpuEnginePeakPercent),
    wddmDedicatedBytes: numeric(memory?.gpu?.dedicated),
    wddmSharedBytes: numeric(memory?.gpu?.shared),
    drmResidentVramBytes: numeric(memory?.drmResidentVramBytes),
  };
}

function summarize(raw, caseName) {
  const faces = caseName === "shared-max" ? 1024 : 16;
  if (raw.faces !== faces || raw.objects !== 32 || raw.series?.length !== 10 || raw.mode !== "capture"
      || raw.volume?.mesh?.triangles !== faces * 32 || raw.series.some(c => numeric(c["run.capture"]?.ms) === null)) {
    throw new Error("unexpected benchmark result");
  }
  return {
    status: "passed",
    display: allowed(raw.volume.display, ["windows", "wayland", "x11"]),
    deviceType: allowed(raw.volume.deviceType, ["IntegratedGpu", "DiscreteGpu", "VirtualGpu", "Cpu", "Other"]),
    trianglesPerPass: faces * 32,
    cycles: raw.series.length,
    captureMs: stats(raw.series.map(cycle => cycle["run.capture"].ms)),
    startMs: stats(raw.series.map(cycle => cycle["run.start"]?.ms)),
    before: snapshot(raw.before?.rust),
    checkpoints: raw.series.filter(cycle => cycle.activeMemory || cycle.after).map(cycle => ({
      cycle: numeric(cycle.cycle),
      active: snapshot(cycle.activeMemory?.rust),
      released: snapshot(cycle.after?.rust),
    })),
  };
}

function compare(files) {
  const rows = files.flatMap((file, index) => {
    const report = JSON.parse(readFileSync(file, "utf8"));
    if (report.schema !== "cryless-t5-report-v1") throw new Error(`Relatório ${index + 1} tem formato desconhecido.`);
    const backend = allowed(report.backend, ["vulkan", "dx12"]);
    return ["shared32", "shared-max"].map(name => {
      const test = report.benchmarks?.[name];
      const active = Array.isArray(test?.checkpoints) ? test.checkpoints.map(sample => sample?.active) : [];
      return {
        relatório: index + 1,
        plataforma: allowed(report.platform, ["linux", "windows"]),
        ambiente: allowed(report.environment, ["native", "virtual"]),
        backend,
        GPU: allowed(test?.deviceType, ["IntegratedGpu", "DiscreteGpu", "VirtualGpu", "Cpu", "Other"]),
        triângulos: name === "shared-max" ? 32768 : 512,
        ciclos: numeric(test?.cycles),
        "captura ms": numeric(test?.captureMs?.median),
        "GPU %": stats(active.map(row => row?.busiestGpuEnginePercent))?.max ?? null,
        "dedicada WDDM MiB": mib(stats(active.map(row => row?.wddmDedicatedBytes))?.max),
        "compartilhada WDDM MiB": mib(stats(active.map(row => row?.wddmSharedBytes))?.max),
        "VRAM residente DRM MiB": mib(stats(active.map(row => row?.drmResidentVramBytes))?.max),
        "RAM disponível MiB": stats(active.map(row => row?.availableSystemMiB))?.min ?? null,
        bancada: allowed(test?.status, ["passed", "failed"]),
        partida: allowed(report.game?.status, ["passed", "failed"]),
        revisão: /^[0-9a-f]{40}$/.test(report.revision ?? "") ? report.revision.slice(0, 7) : "unknown",
      };
    });
  });
  console.table(rows);
}

const mib = value => numeric(value) === null ? null : Math.round(value / 104857.6) / 10;

function collect() {
  const platform = process.platform === "win32" ? "windows" : process.platform;
  const { backend, environment } = values;
  if (!(["windows", "linux"].includes(platform) && ["vulkan", "dx12"].includes(backend)
      && (backend !== "dx12" || platform === "windows") && ["native", "virtual", "unknown"].includes(environment))) {
    throw new Error("Plataforma, backend ou ambiente inválido.");
  }
  const git = spawnSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" });
  const revision = git.stdout?.trim();
  if (!/^[0-9a-f]{40}$/.test(revision ?? "")) throw new Error("Execute na raiz de um clone Git da engine.");
  const diff = spawnSync("git", ["diff", "--quiet", "HEAD", "--", "Cargo.toml", "Cargo.lock", "src", "examples/scenes/pyramids.json",
    "examples/games/it-was-right-there/cena-de-referencia.json", "examples/games/it-was-right-there/roteiro-de-referencia.json"]);
  if (diff.status !== 0) throw new Error("Use uma cópia com o runtime e os dados da partida iguais à revisão Git.");

  const id = randomUUID();
  const output = join("target", "evidence", "t5-reports", `cryless-t5-${id}.json`);
  const localLogs = join(dirname(output), "local-logs", id);
  mkdirSync(localLogs, { recursive: true });
  const env = { ...process.env, EXPECT_BACKEND: backend,
    CRYLESS_BENCH_GPU_COUNTERS: "1", CRYLESS_BENCH_GPU_ENGINES: "1", CRYLESS_BENCH_SYSTEM_MEMORY: "1" };
  delete env.EXPECT_DISPLAY;
  delete env.CRYLESS_GAME_EVIDENCE;
  const engine = join("target", "debug", platform === "windows" ? "cryless.exe" : "cryless");
  const report = { schema: "cryless-t5-report-v1", revision, platform, environment, backend, profile: "dev", benchmarks: {} };
  const run = (name, command, args, timeout = 180000) => {
    console.error(`Executando ${name}...`);
    const result = spawnSync(command, args, { env, timeout, encoding: "utf8", maxBuffer: 8 * 1024 * 1024 });
    writeFileSync(join(localLogs, `${name}.log`), `${result.stdout ?? ""}\n${result.stderr ?? ""}\n${result.error ?? ""}`);
    return result;
  };
  const build = run("build", "cargo", ["build", "--locked"], 600000);
  report.build = { status: build.status === 0 ? "passed" : "failed", exitCode: numeric(build.status) };
  if (build.status === 0) {
    for (const name of ["shared32", "shared-max"]) {
      const result = run(name, process.execPath, ["tools/mcp/bench.mjs", engine, "direct", "capture", backend, name, "10"]);
      if (result.status === 0) {
        try { report.benchmarks[name] = summarize(JSON.parse(result.stdout), name); }
        catch { report.benchmarks[name] = { status: "failed", reason: "invalid_result" }; }
      } else {
        const receivedCode = result.stderr?.match(/^T5_REQUEST_FAILURE \{"code":"([a-z_]+)"\}$/m)?.[1];
        const terminal = result.stderr?.match(/^T5_RUN_FAULT (\{[^\r\n]*\})$/m)?.[1];
        let runFault = null;
        if (terminal) {
          try {
            const fault = JSON.parse(terminal);
            if (reportableErrors.includes(fault.code)) runFault = {
              code: fault.code,
              stage: fault.stage === "acquire" ? fault.stage : null,
              reason: allowed(fault.reason, ["lost", "still_outdated", "validation", "unexpected_status"]),
            };
          } catch { /* local log remains available */ }
        }
        report.benchmarks[name] = { status: "failed", exitCode: numeric(result.status),
          errorCode: reportableErrors.includes(receivedCode) ? receivedCode : null, runFault };
      }
    }
    const game = run("game", process.execPath, ["tools/mcp/test.mjs", engine, "--live"]);
    const passed = game.status === 0 && /It Was Right There OK[\s\S]*191,\s*192,\s*0[\s\S]*MCP OK/.test(game.stdout);
    report.game = { status: passed ? "passed" : "failed", exitCode: numeric(game.status),
      checkpoints: passed ? [0, 48, 96, 152, 191, 192, 0] : null };
  }
  writeFileSync(output, `${JSON.stringify(report, null, 2)}\n`, { flag: "wx" });
  console.log(output);
  if (report.game?.status !== "passed" || Object.values(report.benchmarks).some(test => test.status !== "passed")) process.exitCode = 1;
}

try {
  if (values.help) console.log(usage);
  else if (values.compare && positionals.length) compare(positionals);
  else if (!values.compare && !positionals.length) collect();
  else throw new Error(usage);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
