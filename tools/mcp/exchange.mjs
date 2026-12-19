// A client can stop waiting before the engine completes the request.
export function serialExchange(send, {
  timeoutMs = 30000,
  stallMs = 60000,
  onStall = () => {},
} = {}) {
  let busy = false;
  let ended = false;
  const endedMessage = "Stalled engine session terminated. Outcome unknown and in-memory scene lost. Reconnect to start another session.";
  return async (signal, ...args) => {
    if (ended) throw Error(endedMessage);
    if (signal?.aborted) throw Error("Request cancelled before it was sent.");
    if (busy) throw Error("Session busy. Retry after the pending reply.");
    busy = true;
    let timer;
    let cancel;
    let stallTimer;
    const stalled = new Promise((_, reject) => {
      stallTimer = setTimeout(() => {
        ended = true;
        reject(Error(endedMessage));
        onStall();
      }, stallMs);
    });
    const reply = Promise.resolve().then(() => {
      if (signal?.aborted) throw Error("Request cancelled before it was sent.");
      return send(...args);
    }).finally(() => {
      clearTimeout(stallTimer);
      busy = false;
    });
    const interrupted = new Promise((_, reject) => {
      timer = setTimeout(() => reject(Error("Engine reply timed out. Outcome unknown. Check scene_state before retrying.")), timeoutMs);
      cancel = () => reject(Error("Request cancelled while waiting. Outcome unknown. Check scene_state before retrying."));
      signal?.addEventListener("abort", cancel, { once: true });
    });
    try {
      return await Promise.race([reply, interrupted, stalled]);
    } finally {
      clearTimeout(timer);
      signal?.removeEventListener("abort", cancel);
    }
  };
}
