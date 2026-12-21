import {readdirSync, writeFileSync} from "node:fs";
import {resolve} from "node:path";

const dir = resolve(import.meta.dir,"src/std");
const rows = [];
for (const file of readdirSync(dir).filter(f=>f.endsWith(".component.js")).sort()) {
  const key = file.slice(0,-".component.js".length);
  if (!/^[a-z_]+$/.test(key)) throw Error(file);
  const {default: part} = await import(resolve(dir,file));
  if (part.type!=="definition" || !part.children?.length) throw Error(file);
  writeFileSync(resolve(process.argv[2],key+".json"), JSON.stringify(part));
  const kernels = new Set<string>();
  function visit(node: typeof part) {
    const src = node.props?.source;
    if (node.type==="code_model" && src?.startsWith("kernel:")) kernels.add(src.slice(7));
    node.children?.forEach(visit);
  }
  visit(part);
  rows.push(`"${key}" => (include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/std/${file}")), include_str!("${key}.json"), &${JSON.stringify([...kernels])}),`);
}
writeFileSync(resolve(process.argv[2],"components.rs"),
  `pub(crate) fn component(key:&str)->Option<(&'static str,&'static str,&'static [&'static str])> {Some(match key {\n${rows.join("\n")}\n_=>return None})}\n`);
