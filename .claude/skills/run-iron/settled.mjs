/** Wait until nothing more will be drawn, so two pictures can be compared. A
 *  page that never stops is taken as it is after a while. */
export async function settled(page) {
  for (let i = 0; i < 40; i++) {
    if ((await page.evaluate(() => window.__iron.command({ op: "frame_stats" }))).settled) return;
    await page.waitForTimeout(50);
  }
}
