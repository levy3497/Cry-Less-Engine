import { readdir, readFile } from "node:fs/promises";
import { setTimeout as delay } from "node:timers/promises";

export async function linuxSystemMemory() {
  const text = await readFile("/proc/meminfo", "utf8");
  const kib = name => Number(text.match(new RegExp(`^${name}:\\s+(\\d+) kB$`, "m"))?.[1]);
  return {
    availableMiB: kib("MemAvailable") / 1024,
    commitPercent: 100 * kib("Committed_AS") / kib("CommitLimit"),
  };
}

async function drmClients(pid) {
  const path = `/proc/${pid}/fdinfo`;
  const files = await readdir(path).catch(() => []);
  const clients = new Map();
  for (const text of await Promise.all(files.map(file => readFile(`${path}/${file}`, "utf8").catch(() => "")))) {
    const fields = new Map(Array.from(text.matchAll(/^(drm-[^:\s]+):\s*([^\r\n]+)$/gm), match => [match[1], match[2].trim()]));
    const client = fields.get("drm-client-id");
    if (!/^\d+$/.test(client ?? "")) continue;
    clients.set(`${fields.get("drm-pdev") ?? ""}/${client}`, fields);
  }
  return clients;
}

function memoryVram(clients) {
  let bytes = null;
  for (const fields of clients.values()) {
    const value = fields.get("drm-resident-vram") ?? fields.get("drm-memory-vram");
    const match = value?.match(/^(\d+)(?:\s+(KiB|MiB))?$/);
    if (match) bytes = (bytes ?? 0) + Number(match[1]) * ({ KiB: 1024, MiB: 1048576 }[match[2]] ?? 1);
  }
  return bytes;
}

export async function linuxGpuCounters(pid, measureEngines) {
  const before = await drmClients(pid);
  if (before.size === 0) return { drmResidentVramBytes: null, gpuEnginePeakPercent: null };
  if (!measureEngines) return { drmResidentVramBytes: memoryVram(before), gpuEnginePeakPercent: null };
  const start = process.hrtime.bigint();
  await delay(1000);
  const after = await drmClients(pid);
  const elapsedNs = Number(process.hrtime.bigint() - start);
  const usage = [];
  for (const [client, fields] of after) {
    for (const [key, value] of fields) {
      const engine = key.match(/^drm-engine-(?!capacity-)(.+)$/)?.[1];
      const previous = before.get(client)?.get(key)?.match(/^(\d+) ns$/)?.[1];
      const current = value.match(/^(\d+) ns$/)?.[1];
      if (!engine || previous === undefined || current === undefined) continue;
      const capacity = Number(fields.get(`drm-engine-capacity-${engine}`) ?? 1);
      const delta = BigInt(current) - BigInt(previous);
      if (delta >= 0 && Number.isInteger(capacity) && capacity > 0) {
        usage.push(100 * Number(delta) / (elapsedNs * capacity));
      }
    }
  }
  return { drmResidentVramBytes: memoryVram(after), gpuEnginePeakPercent: usage.length ? Math.max(...usage) : null };
}
