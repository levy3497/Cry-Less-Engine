import { spawn } from "node:child_process";
import { once } from "node:events";
import assert from "node:assert/strict";
import { test } from "node:test";
import { serialExchange } from "./exchange.mjs";

for (const interrupt of ["timeout", "abort"]) {
  test("drains the pending reply after " + interrupt, async () => {
    let finish;
    const slow = new Promise(resolve => { finish = resolve; });
    const exchange = serialExchange(request => request === "slow" ? slow : request, { timeoutMs: 25, stallMs: 5000 });
    const controller = new AbortController();
    const pending = exchange(controller.signal, "slow");
    if (interrupt === "abort") {
      await Promise.resolve();
      controller.abort();
    }
    await assert.rejects(pending, interrupt === "abort" ? /cancelled/ : /timed out/);
    await assert.rejects(exchange(undefined, "next"), /busy/);
    finish("old");
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(await exchange(undefined, "next"), "next");
    controller.abort();
    await assert.rejects(exchange(controller.signal, "unsent"), /before it was sent/);
  });
}

test("an engine that never replies is terminated without sending queued work", async () => {
  let stop;
  const stopped = new Promise(resolve => { stop = resolve; });
  const sent = [];
  const exchange = serialExchange(request => {
    sent.push(request);
    return new Promise(() => {});
  }, { timeoutMs: 10, stallMs: 35, onStall: stop });
  await assert.rejects(exchange(undefined, "slow"), /timed out/);
  await assert.rejects(exchange(undefined, "late"), /busy/);
  await stopped;
  await assert.rejects(exchange(undefined, "new"), /terminated.*scene lost/i);
  assert.deepEqual(sent, ["slow"]);
});

test("the watchdog can stop a subprocess that never writes a reply", async () => {
  const child = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore" });
  await once(child, "spawn");
  const exited = once(child, "exit");
  try {
    const exchange = serialExchange(() => new Promise(() => {}), {
      timeoutMs: 20, stallMs: 60, onStall: () => child.kill("SIGKILL"),
    });
    await assert.rejects(exchange(undefined, "pending"), /timed out/);
    const [code, signal] = await exited;
    assert.ok(signal || code !== 0);
    await assert.rejects(exchange(undefined, "after exit"), /terminated/);
  } finally { child.kill("SIGKILL"); }
});

test("cancellation before dispatch leaves the engine untouched", async () => {
  const controller = new AbortController();
  let sent = 0;
  const exchange = serialExchange(() => ++sent);
  const pending = exchange(controller.signal);
  controller.abort();
  await assert.rejects(pending, /cancelled/);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(sent, 0);
  assert.equal(await exchange(undefined), 1);
});
