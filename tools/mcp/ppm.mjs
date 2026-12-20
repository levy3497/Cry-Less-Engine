import assert from "node:assert/strict";

export function validatePpm(pixels, shot, run, requested = [768, 512]) {
  const { width, height } = shot;
  assert.ok(Number.isInteger(width) && width > 0 && Number.isInteger(height) && height > 0);
  assert.deepEqual([width, height], [run.width, run.height]);
  if (process.env.CRYLESS_REQUIRE_EXACT_SIZE === "1") assert.deepEqual([width, height], requested);
  if (width !== requested[0] || height !== requested[1]) {
    assert.deepEqual([run.requested_width, run.requested_height], requested);
  } else {
    assert.equal(run.requested_width, undefined);
    assert.equal(run.requested_height, undefined);
  }
  const header = Buffer.from(`P6\n${width} ${height}\n255\n`);
  assert.deepEqual(pixels.subarray(0, header.length), header);
  assert.equal(pixels.length, header.length + width * height * 3);
  return header.length;
}

export function referencePoint(x, y, width, height) {
  const px = Math.round(width / 2 + (x - 384) * height / 512);
  const py = Math.round(height / 2 + (y - 256) * height / 512);
  assert.ok(px >= 0 && px < width && py >= 0 && py < height, "reference point outside capture");
  return [px, py];
}
