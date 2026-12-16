/**
 * The answer gate: the only thing a participant talks to. I/O-free (the host wires
 * `record`, `save` and `run` to disk and the page), so the tests drive it directly.
 *
 * Phase `look`: GET /brief and GET /view/<n>.png only. Every other request is refused
 * (423 for the SDK, 404 otherwise) and logged. POST /diagnosis validates and, once,
 * locks the first answer: it must cite fetched images at pixel positions.
 * Phase `work`: POST /run executes page scripts against the full SDK (as trial-host.ts),
 * POST /revise records a correction to the diagnosis without touching the locked one,
 * POST /done ends the trial with the participant's reply.
 *
 * Every request becomes one record in a sha256 hash chain. Records before the lock go
 * to the pre-answer log, records after it to the post-answer log; the lock record holds
 * the locked answer's hash, so either log can be checked against the other.
 */
import { createHash } from "node:crypto";
import { LABELS, VIEWS, type Axis, type Label } from "./cases";

export type Citation = { image: number; at: [number, number]; feature: string; saw: string };
export type Diagnosis = { aligned: boolean; element?: Label | null; axis?: Axis | null; direction?: "+" | "-" | null; evidence: Citation[]; summary: string };
export type Phase = "look" | "work" | "done";
export type Req = { method: string; path: string; contentType?: string | null; origin?: boolean; body?: string };
export type Res = { status: number; type: string; body: string | Uint8Array };
export type Rec = { seq: number; at: number; phase: Phase; method: string; path: string; status: number; event: string; bodySha: string | null; prev: string; hash: string; detail?: unknown };
export type Image = { n: number; png: Uint8Array; size: [number, number] };

export const sha = (s: string | Uint8Array) => createHash("sha256").update(s).digest("hex");

export function validate(raw: unknown, fetched: Set<number>, sizes: Map<number, [number, number]>): { ok: true; value: Diagnosis } | { ok: false; errors: string[] } {
  const e: string[] = [];
  const d = raw as Record<string, any>;
  if (!d || typeof d !== "object" || Array.isArray(d)) return { ok: false, errors: ["send a JSON object"] };
  if (typeof d.aligned !== "boolean") e.push("aligned: true or false");
  if (d.aligned === false) {
    if (!LABELS.includes(d.element)) e.push(`element: one of ${LABELS.join(", ")}`);
    if (d.axis !== "x" && d.axis !== "y") e.push("axis: x or y");
    if (d.direction !== "+" && d.direction !== "-") e.push("direction: + or -");
  }
  if (d.aligned === true) for (const k of ["element", "axis", "direction"]) if (d[k] !== undefined && d[k] !== null) e.push(`${k}: omit when aligned`);
  if (!fetched.size) e.push("fetch and inspect the images before answering");
  if (!Array.isArray(d.evidence) || d.evidence.length < 1 || d.evidence.length > 12) e.push("evidence: 1 to 12 citations");
  else d.evidence.forEach((c: any, i: number) => {
    const at = `evidence[${i}]`;
    if (!c || typeof c !== "object") return e.push(`${at}: an object`);
    if (!sizes.has(c.image)) e.push(`${at}.image: one of ${[...sizes.keys()].join(", ")}`);
    else if (!fetched.has(c.image)) e.push(`${at}.image: view ${c.image} was not fetched before answering`);
    const size = sizes.get(c.image);
    if (!Array.isArray(c.at) || c.at.length !== 2 || !c.at.every((v: unknown) => typeof v === "number" && Number.isFinite(v))) e.push(`${at}.at: [x, y] in image pixels`);
    else if (size && (c.at[0] < 0 || c.at[1] < 0 || c.at[0] > size[0] || c.at[1] > size[1])) e.push(`${at}.at: inside the ${size[0]}×${size[1]} image`);
    if (typeof c.feature !== "string" || !c.feature.trim() || c.feature.length > 40) e.push(`${at}.feature: a short name for what is there`);
    if (typeof c.saw !== "string" || c.saw.trim().length < 12) e.push(`${at}.saw: what you see there, in words`);
  });
  if (typeof d.summary !== "string" || d.summary.trim().length < 20) e.push("summary: your diagnosis and why, in words");
  if (e.length) return { ok: false, errors: e };
  const value: Diagnosis = {
    aligned: d.aligned, ...(d.aligned ? {} : { element: d.element, axis: d.axis, direction: d.direction }),
    evidence: d.evidence.map((c: any) => ({ image: c.image, at: [c.at[0], c.at[1]], feature: c.feature.trim(), saw: c.saw.trim() })),
    summary: d.summary.trim(),
  };
  return { ok: true, value };
}

export class Gate {
  phase: Phase = "look";
  locked: { diagnosis: Diagnosis; sha: string; seq: number; at: number } | null = null;
  revisions: { diagnosis: Diagnosis; seq: number; at: number }[] = [];
  reply: string | null = null;
  fetched = new Set<number>();
  denied = 0;
  rejected = 0;
  calls = 0;
  private seq = 0;
  private head: string;
  private busy = false;
  private sizes: Map<number, [number, number]>;
  private pngs: Map<number, Uint8Array>;

  constructor(private o: {
    brief: () => string; images: Image[];
    run: (script: string) => Promise<unknown>;
    record: (r: Rec) => void;
    now?: () => number;
    /** Genesis of the chain: the host passes its sealed commitment, so the log is bound to the case. */
    genesis: string;
  }) {
    this.head = o.genesis;
    this.sizes = new Map(o.images.map((i) => [i.n, i.size]));
    this.pngs = new Map(o.images.map((i) => [i.n, i.png]));
  }

  private log(req: Req, status: number, event: string, detail?: unknown) {
    const r = { seq: ++this.seq, at: (this.o.now ?? Date.now)(), phase: this.phase, method: req.method, path: req.path, status, event, bodySha: req.body ? sha(req.body) : null, prev: this.head, ...(detail === undefined ? {} : { detail }) };
    const hash = sha(JSON.stringify(r));
    this.head = hash;
    this.o.record({ ...r, hash });
    return r.seq;
  }
  private json(status: number, body: unknown): Res { return { status, type: "application/json", body: JSON.stringify(body) }; }

  async handle(req: Req): Promise<Res> {
    const { method, path } = req;
    if (req.origin) { this.log(req, 403, "refused: browser origin"); return this.json(403, { error: "no browser requests" }); }
    if (this.busy) { this.log(req, 409, "refused: busy"); return this.json(409, { error: "one request at a time" }); }
    this.busy = true;
    try { return await this.route(req, method, path); } finally { this.busy = false; }
  }

  private async route(req: Req, method: string, path: string): Promise<Res> {
    const view = /^\/view\/(\d+)\.png$/.exec(path);
    if (method === "GET" && path === "/brief") { this.log(req, 200, "brief"); return { status: 200, type: "text/plain; charset=utf-8", body: this.o.brief() }; }
    if (method === "GET" && view) {
      const n = Number(view[1]), png = this.pngs.get(n);
      if (!png) { this.log(req, 404, "no such view"); return this.json(404, { error: `views are 1 to ${this.pngs.size}` }); }
      if (this.phase === "look") this.fetched.add(n);
      this.log(req, 200, "view", { n, sha: sha(png) });
      return { status: 200, type: "image/png", body: png };
    }
    if (method === "POST" && path === "/diagnosis") {
      if (this.phase !== "look") { this.log(req, 409, "refused: already locked"); return this.json(409, { error: "the first diagnosis is locked; POST /revise to record a correction" }); }
      let raw: unknown;
      try { raw = JSON.parse(req.body ?? ""); } catch { raw = null; }
      const v = validate(raw, this.fetched, this.sizes);
      if (!v.ok) { this.rejected++; this.log(req, 400, "rejected answer", { errors: v.errors }); return this.json(400, { error: "not locked", errors: v.errors }); }
      const text = JSON.stringify(v.value), s = sha(text);
      const seq = this.log(req, 200, "locked", { diagnosis: v.value, sha: s, fetched: [...this.fetched].sort() });
      this.locked = { diagnosis: v.value, sha: s, seq, at: (this.o.now ?? Date.now)() };
      this.phase = "work";
      return this.json(200, { locked: true, sha256: s, next: "The SDK is open: POST /run (application/javascript) runs a script against `iron`. Inspect, correct the bench, POST /revise if your diagnosis changes, then POST /done with {\"reply\": \"...\"}." });
    }
    if (method === "POST" && (path === "/run" || path === "/revise" || path === "/done") && this.phase === "look") {
      this.denied++;
      this.log(req, 423, "denied: before diagnosis");
      return this.json(423, { error: "locked until a diagnosis is recorded: POST /diagnosis first (GET /brief)" });
    }
    if (this.phase === "done") { this.log(req, 410, "refused: trial over"); return this.json(410, { error: "the trial is over" }); }
    if (method === "POST" && path === "/run") {
      if (req.contentType !== "application/javascript") { this.log(req, 415, "refused: content type"); return this.json(415, { error: "send application/javascript" }); }
      const n = ++this.calls;
      try {
        const result = await this.o.run(req.body ?? "");
        this.log(req, 200, "run", { call: n });
        return this.json(200, result);
      } catch (error) {
        this.log(req, 200, "run failed", { call: n, error: String(error) });
        return this.json(200, { ok: false, error: String(error) });
      }
    }
    if (method === "POST" && path === "/revise") {
      let raw: unknown;
      try { raw = JSON.parse(req.body ?? ""); } catch { raw = null; }
      const v = validate(raw, new Set(this.sizes.keys()), this.sizes);
      if (!v.ok) { this.log(req, 400, "rejected revision", { errors: v.errors }); return this.json(400, { error: "not recorded", errors: v.errors }); }
      const seq = this.log(req, 200, "revised", { diagnosis: v.value });
      this.revisions.push({ diagnosis: v.value, seq, at: (this.o.now ?? Date.now)() });
      return this.json(200, { recorded: true, locked: this.locked!.sha });
    }
    if (method === "POST" && path === "/done") {
      let reply = "";
      try { reply = String(JSON.parse(req.body ?? "{}").reply ?? ""); } catch { reply = req.body ?? ""; }
      this.reply = reply;
      this.log(req, 200, "done", { replySha: sha(reply) });
      this.phase = "done";
      return this.json(200, { done: true });
    }
    this.log(req, 404, "unknown");
    return this.json(404, { error: "GET /brief for what you can do" });
  }
}

/** Checks a log's chain from its genesis; returns the first broken seq, or null. */
export function verifyChain(recs: Rec[], genesis: string): number | null {
  let prev = genesis;
  for (const r of recs) {
    const { hash, ...rest } = r;
    if (r.prev !== prev || sha(JSON.stringify(rest)) !== hash) return r.seq;
    prev = hash;
  }
  return null;
}

/** View sizes as the brief states them (PNG px). */
export const viewSize = (n: number): [number, number] => {
  const v = VIEWS[n - 1];
  return [Math.round((v.region[2] - v.region[0]) * v.density), Math.round((v.region[3] - v.region[1]) * v.density)];
};
