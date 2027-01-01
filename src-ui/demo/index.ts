/**
 * The demo (plans/specs/demo.md): an Iron document like any other, saved as
 * `demo.json`. To change it, open it in Iron, edit, and save it back over the
 * file. Loaded only when a page wants it.
 */
export async function demoDocument(): Promise<string> {
  // `?demo=scene`: a document of the test scripts', from tests/fixtures.
  const fixture = new URLSearchParams(location.search).get('demo');
  if (fixture === 'fourier') return (await import('./fourier.json?raw')).default;   // the lesson in steps, demo/fourier
  if (import.meta.env.DEV && fixture) {
    const r = await fetch(`${import.meta.env.BASE_URL}tests/fixtures/${encodeURIComponent(fixture)}.json`);
    if (!r.ok) throw new Error(`No fixture named ${fixture}`);
    return r.text();
  }
  return (await import('./demo.json?raw')).default;
}
