import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [binary, backend = "vulkan", display] = process.argv.slice(2);
const engine = resolve(binary);
const dir = mkdtempSync(join(tmpdir(), "cryless-resolution-"));
const transform = position => ({ position, rotation_degrees: [0, 0, 0], scale: [0.55, 0.55, 0.55] });
const calibration = JSON.stringify({
  schema: 1,
  state: {
    id: "calibration",
    camera: { position: [0, 0, 6], target: [0, 0, 0], fov_y_degrees: 40 },
    meshes: [{
      id: "square",
      triangles: [
        [[-1, -1, 0], [1, -1, 0], [1, 1, 0]],
        [[-1, -1, 0], [1, 1, 0], [-1, 1, 0]],
      ],
    }],
    objects: [
      { id: "cube", transform: transform([0, 0, 0]) },
      { id: "mesh", mesh: "square", transform: transform([1.35, 0, 0]) },
    ],
  },
});

function capture(args, width, height, input) {
  const path = join(dir, args[0] + "-" + width + "x" + height + ".ppm");
  const result = spawnSync(engine, [
    ...args, "--backend", backend, "--width", width, "--height", height,
    "--frames", "1", "--capture", path,
  ], { encoding: "utf8", input, timeout: 60_000 });
  if (result.error) throw result.error;
  assert.equal(result.status, 0, result.stdout || result.stderr);
  const { data } = JSON.parse(result.stdout);
  assert.equal(data.backend.toLowerCase(), backend);
  if (display) assert.equal(data.display, display);
  if (data.width !== width || data.height !== height) {
    assert.deepEqual([data.requested_width, data.requested_height], [width, height]);
    console.log("Requested", width, height, "effective", data.width, data.height);
  } else {
    assert.equal(data.requested_width, undefined);
    assert.equal(data.requested_height, undefined);
  }
  if (process.env.CRYLESS_REQUIRE_EXACT_SIZE === "1") {
    assert.deepEqual([data.width, data.height], [width, height]);
  }
  const header = Buffer.from("P6\n" + data.width + " " + data.height + "\n255\n");
  const ppm = readFileSync(path);
  assert.deepEqual(ppm.subarray(0, header.length), header);
  assert.equal(ppm.length, header.length + data.width * data.height * 3);
  return { data, rgb: ppm.subarray(header.length) };
}

function verifySquares({ data: { width, height }, rgb }) {
  const bounds = [0, 1].map(() => ({ left: width, right: -1, top: height, bottom: -1 }));
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = (y * width + x) * 3;
      // The orange front faces stand out from the blue floor and backdrop.
      if (rgb[i] < 100 || rgb[i] - rgb[i + 2] < 60) continue;
      const box = bounds[x < width / 2 + height * 0.155 ? 0 : 1];
      box.left = Math.min(box.left, x);
      box.right = Math.max(box.right, x);
      box.top = Math.min(box.top, y);
      box.bottom = Math.max(box.bottom, y);
    }
  }
  for (const box of bounds) {
    const w = box.right - box.left + 1;
    const h = box.bottom - box.top + 1;
    assert.ok(h > height * 0.20 && h < height * 0.32, JSON.stringify(box));
    // The texture mask may omit a few pixels near the face borders.
    assert.ok(Math.abs(w - h) <= h * 0.05, JSON.stringify(box));
  }
}

function verifyGame({ data, rgb }) {
  assert.equal(data.game.step, 0);
  assert.deepEqual(data.game.xz, [0, 3]);
  let player = 0;
  let goal = 0;
  for (let i = 0; i < rgb.length; i += 3) {
    if (rgb[i] > 140 && rgb[i] - rgb[i + 2] > 80) player++;
    if (rgb[i + 1] > rgb[i] + 50 && rgb[i + 1] > rgb[i + 2] + 50) goal++;
  }
  assert.ok(player > 100 && goal > 100, "player and goal are visible");
}

try {
  for (const [width, height] of [[641, 480], [1280, 720], [1920, 1080]]) {
    verifySquares(capture(["scene", "--stdin"], width, height, calibration));
    verifyGame(capture(["game", "play"], width, height));
  }
  console.log("T6 resolution OK");
} finally {
  rmSync(dir, { recursive: true, force: true });
}
