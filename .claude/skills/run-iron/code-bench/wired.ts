/** Turns `function draw(inputs, ui) { return { data, scene } }`, plain values in and out, into a code model that
 *  works all of it out again when anything it reads changes: how these documents' models are written, so that the
 *  harness can call the same `draw`. `outputs` names the fields of `data`. */
export const wired = (draw: string, outputs: string[]) => `${draw}

defineModel((inputs, ui) => {
  const now = ui.derived(() => draw(Object.fromEntries(Object.keys(inputs).map((k) => [k, inputs[k]()])), ui));
  return { outputs: Object.fromEntries(${JSON.stringify(outputs)}.map((k) => [k, () => now().data[k]])), scene: ui.items(() => now().scene) };
});`;
/** Its `draw`, to call. */
export const drawOf = (source: string) => new Function("defineModel", `${source}\nreturn draw;`)(() => {}) as (inputs: any, ui: any) => { data: any; scene: any[] };
