// The things of the source, read from it: a struct or a class with its fields, their types and what is said of them.
//   thing('core/iron_document/src/programs.rs#Programs')  → { name, file, line, says, fields: [{ name, type, says }] }
import { readFileSync } from 'node:fs';
import { lineOf } from './code.js';
const texts = {}, read = (file) => (texts[file] ??= readFileSync(new URL('../' + file, import.meta.url), 'utf8'));
/** The comment right above line `i` (from 0), in one line. */
const above = (lines, i) => { const out = []; for (let k = i - 1; k >= 0; k--) { const l = lines[k].trim(); if (/^#\[/.test(l) || l === '') { if (l === '') break; continue; } const m = l.match(/^(?:\/\/\/?|\/\*\*|\*(?!\/))\s?(.*?)(?:\*\/)?$/); if (!m && l !== '*/') break; if (m) out.unshift(m[1]); if (l.startsWith('/**')) break; } return out.join(' ').trim(); };
export const thing = (ref) => {
  const [file, name] = ref.split('#'), text = read(file), lines = text.split('\n'), at = lineOf(file, text, name) - 1, rust = file.endsWith('.rs');
  if (at < 0) throw new Error(`${ref}: not there`);
  const field = rust ? /^ {4}(?:pub(?:\([^)]*\))? )?(\w+): (.*?),?$/ : /^ {2}(?:private |public |readonly )*(\w+)(?:\?)?(?:: ([^=;]+?))?(?: = (.*?))?;/, fields = [];
  for (let i = at + 1; i < lines.length && !/^}/.test(lines[i]); i++) {
    const m = lines[i].match(field);
    // What only tests have is no part of it.
    if (m && !/^\s*(return|const|let)\b/.test(lines[i]) && !/#\[cfg\(test\)\]/.test(lines[i - 1])) fields.push({ name: m[1], type: (m[2] ?? m[3]?.match(/^new (\w+(?:<.*>)?)\(/)?.[1] ?? '').trim(), says: above(lines, i) });
  }
  return { name, file, line: at + 1, says: above(lines, at), fields };
};
