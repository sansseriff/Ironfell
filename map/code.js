// Where a name of the map stands in the source: 'path#Name', 'path#Name.member'. Line numbers are found and never written down.
const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const RUST = (n) => `^\\s*(?:#\\[[^\\]]*\\]\\s*)*(?:pub(?:\\([^)]*\\))? )?(?:async |unsafe |const )*(?:fn|struct|enum|trait|type|const|static|mod|union) ${n}\\b`;
const TS = (n) => `^\\s*(?:export )?(?:default )?(?:declare )?(?:abstract )?(?:async )?(?:function\\*?|class|interface|type|enum|const|let) ${n}\\b|^\\s*(?:const|let) [^=]*\\b${n} = |^\\s*(?:const|let) .*, ${n} = `;
const MEMBER = { rs: (n) => `^\\s*(?:pub(?:\\([^)]*\\))? )?(?:fn )?${n}\\b\\s*(?:[:,({<=]|$)`, ts: (n) => `^\\s*(?:private |public |readonly |static |async |get |set )*${n}\\??\\s*[:(=,]|[{;,(] ?(?:private |readonly )?${n}\\??:` };
const kind = (file) => (file.endsWith('.rs') ? 'rs' : 'ts');

/** The line after a block that begins at `from`: up to the brace that closes it. */
const close = (lines, from) => { let depth = 0, open = false; for (let i = from; i < lines.length; i++) { for (const c of lines[i].replace(/\/\/.*|'(?:\\.|[^'\\])'|"(?:\\.|[^"\\])*"/g, '')) { if (c === '{') { depth++; open = true; } if (c === '}') depth--; } if (open && depth <= 0) return i + 1; if (!open && /;\s*$/.test(lines[i])) return i + 1; } return lines.length; };

/** `text` is what the file says. The line, from 1, or null. */
export const lineOf = (file, text, name) => {
  const lines = text.split('\n'), [top, member] = name.split('.'), k = kind(file), is = (re) => { const r = new RegExp(re); return (l) => r.test(l); };
  const heads = lines.flatMap((l, i) => is((k === 'rs' ? RUST : TS)(esc(top)))(l) ? [i] : []);
  if (!member) return heads.length ? heads[0] + 1 : null;
  // A member stands in the thing itself, or in an `impl` of it.
  const impl = k === 'rs' ? lines.flatMap((l, i) => new RegExp(`^impl\\b.*\\b${esc(top)}\\b`).test(l) ? [i] : []) : [], has = is(MEMBER[k](esc(member)));
  for (const at of [...heads, ...impl]) for (let i = k === 'ts' ? at : at + 1, end = close(lines, at); i < end; i++) if (!/^\s*(\/\/|\*)/.test(lines[i]) && has(lines[i])) return i + 1;
  return null;
};

/** The names of the fields of a Rust struct, in order. */
export const fieldsOf = (text, name) => {
  const lines = text.split('\n'), at = lines.findIndex((l) => new RegExp(`^\\s*(?:pub(?:\\([^)]*\\))? )?struct ${esc(name)}\\b`).test(l));
  return at < 0 ? null : lines.slice(at + 1, close(lines, at)).flatMap((l) => l.match(/^ {4}(?:pub(?:\([^)]*\))? )?(\w+):/)?.[1] ?? []);
};
