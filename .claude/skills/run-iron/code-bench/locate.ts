/**
 * The human's eyes for targets a page does not name: given a screenshot and
 * numbered candidates (centres, sizes, colours), a small model says which are
 * which ("the ground vias"), as a person looking at the page would. Used for
 * either arm when names and keys say nothing; logged with each check.
 */
import { mkdtempSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export type Candidate = { i: number; x: number; y: number; w: number; h: number; fill?: string; stroke?: string; hint?: string };

export async function locate(question: string, shot: string, cands: Candidate[], model = process.env.LOCATOR_MODEL ?? "claude-haiku-5-5"): Promise<number[]> {
  if (!cands.length) return [];
  const dir = mkdtempSync("/tmp/iron-locate-");
  const list = cands.map((c, n) => `${n}: centre (${Math.round(c.x)}, ${Math.round(c.y)}) size ${Math.round(c.w)}×${Math.round(c.h)}${c.fill ? ` fill ${c.fill}` : ""}${c.stroke ? ` stroke ${c.stroke}` : ""}${c.hint ? ` ${c.hint}` : ""}`).join("\n");
  writeFileSync(join(dir, "candidates.txt"), list);
  const prompt = `Look at the screenshot ${shot} (coordinates are its pixels) and the numbered candidate shapes in ${join(dir, "candidates.txt")}. ${question} Use the legend and labels on the page. Answer with only a JSON array of candidate numbers, e.g. [3, 7]; [] if none.`;
  const proc = Bun.spawn(["claude", "-p", prompt, "--model", model, "--tools", "Read", "--strict-mcp-config", "--permission-mode", "bypassPermissions", "--system-prompt", "You identify elements on a page from a screenshot. Answer only with JSON."], { cwd: dir, stdout: "pipe", stderr: "pipe" });
  const out = await new Response(proc.stdout).text();
  await proc.exited;
  const m = out.match(/\[[\d,\s]*\]/);
  return m ? (JSON.parse(m[0]) as number[]).filter((n) => n >= 0 && n < cands.length).map((n) => cands[n].i) : [];
}
