// Measure the normal editor. No probe build, replacement worker or synthetic animation.
import { chromium } from 'playwright-core';
import { counters, diff } from './coax-counters.mjs';
import { readFileSync } from 'node:fs';
const browser = await chromium.launch({executablePath:process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',args:['--use-angle=metal','--enable-gpu','--ignore-gpu-blocklist']});
try {
  const page = await browser.newPage({viewport:{width:1680,height:1000}});
  const cdp = await browser.newBrowserCDPSession();
  const cpu = async () => (await cdp.send('SystemInfo.getProcessInfo')).processInfo;
  const stats = () => page.evaluate(()=>window.__iron.command({op:'frame_stats'}));
  page.on('pageerror',e=>{throw e});
  await page.goto((process.env.BASE || 'http://localhost:5173/Ironfell/')+'?demo&showcase=0');
  await page.waitForFunction(()=>window.__documentOpened && window.__iron.engine === 'retained');
  const sample = async label => {
    const start = await stats(), a = await counters(cpu);
    await page.waitForTimeout(1800);
    const b = await counters(cpu), end = await stats();
    const n = end.views.viewer - start.views.viewer;
    if(label==='coax' && n<20) throw Error('inactive viewer');
    const units = label==='coax' ? n : end.t-start.t;
    const work = Object.fromEntries(Object.entries(end.work||{}).map(([k,v])=>[k,(v-start.work[k])/units]));
    console.log(JSON.stringify({label,n,seconds:end.t-start.t,work,...diff(a,b,units)}));
  };
  await page.waitForTimeout(2800);
  await sample('idle');
  await page.evaluate(doc=>window.__iron.load(doc),readFileSync(process.env.COAX_FIXTURE,'utf8'));
  await page.waitForTimeout(4500);
  for (let i=0;i<3;i++) await sample('coax');
} finally { await browser.close(); }
