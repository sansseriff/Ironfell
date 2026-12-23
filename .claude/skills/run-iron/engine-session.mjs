// Chrome routes engine-worker CDP messages through the page session.
import assert from "node:assert/strict";
export async function engineSession(page) {
  const cdp = await page.context().newCDPSession(page);
  const pending = new Map();
  let sessionId,
    seq = 0;
  cdp.on("Target.attachedToTarget", (e) => {
    if (e.targetInfo.type === "worker" && e.targetInfo.url.includes("/worker.ts")) sessionId = e.sessionId;
  });
  cdp.on("Target.receivedMessageFromTarget", (e) => {
    const { id, result, error } = JSON.parse(e.message);
    if (!pending.has(id)) return;
    const { resolve, reject } = pending.get(id);
    pending.delete(id);
    if (error) reject(Error(error.message));
    else resolve(result);
  });
  await cdp.send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: false, flatten: false });
  assert(sessionId, "engine worker missing");
  async function worker(method, params = {}) {
    const id = ++seq;
    const reply = new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
    await cdp.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id, method, params }) });
    return reply;
  }
  return { cdp, worker };
}
