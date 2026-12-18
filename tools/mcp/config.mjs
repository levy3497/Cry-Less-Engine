import { access } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const path = relative => fileURLToPath(new URL(relative, import.meta.url));
const args = [path("server.mjs"), path("../../target/debug/cryless" +
  (process.platform === "win32" ? ".exe" : "")),
  path("../../examples/projects/minimal"), path("../../target/captures")];
await access(args[1]).catch(() => { throw Error("Run cargo build --locked first"); });
const server = { command: process.execPath, args };
if (process.platform === "linux") {
  server.env = Object.fromEntries(["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "DISPLAY", "XAUTHORITY"]
    .filter(key => process.env[key]).map(key => [key, process.env[key]]));
}
console.log(JSON.stringify({ mcpServers: { cryless: server } }, null, 2));
