/** How the chat words what an agent did: tool calls as short sentences, and durations. */

const FILE_VERBS: Record<string, [running: string, done: string]> = {
  Read: ['Reading', 'Read'],
  Write: ['Writing', 'Wrote'],
  Edit: ['Editing', 'Edited'],
  MultiEdit: ['Editing', 'Edited'],
  NotebookEdit: ['Editing', 'Edited'],
};

const field = (input: unknown, ...keys: string[]): string => {
  if (!input || typeof input !== 'object') return '';
  for (const key of keys) {
    const value = (input as Record<string, unknown>)[key];
    if (typeof value === 'string' && value.trim()) return value.trim().split('\n')[0];
  }
  return '';
};
const fileName = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

/** `Edited beam.ts`, `Ran python3 trace.py`: a verb and what it was done to.
 *  `code` says the subject is code or a path, to be set in the mono font. */
export function toolLabel(name: string, input: unknown, running: boolean): { verb: string; subject: string; code: boolean } {
  const file = FILE_VERBS[name];
  if (file) return { verb: file[running ? 0 : 1], subject: fileName(field(input, 'file_path', 'path', 'notebook_path')), code: true };
  switch (name) {
    case 'Bash': {
      const about = field(input, 'description');
      return about
        ? { verb: about, subject: '', code: false }
        : { verb: running ? 'Running' : 'Ran', subject: field(input, 'command'), code: true };
    }
    case 'Grep': case 'Glob': return { verb: running ? 'Searching for' : 'Searched for', subject: field(input, 'pattern', 'query'), code: true };
    case 'WebSearch': return { verb: running ? 'Searching the web for' : 'Searched the web for', subject: field(input, 'query'), code: false };
    case 'WebFetch': return { verb: running ? 'Reading' : 'Read', subject: field(input, 'url'), code: false };
    case 'Task': case 'Agent': return { verb: running ? 'Delegating' : 'Delegated', subject: field(input, 'description', 'prompt'), code: false };
  }
  const mcp = /^mcp__([^_]+)__(.+)$/.exec(name);
  const tool = mcp?.[2] ?? name;
  switch (tool) {
    case 'iron_run': return { verb: running ? 'Working in the document' : 'Worked in the document', subject: '', code: false };
    case 'iron_capture': return { verb: running ? 'Looking at' : 'Looked at', subject: field(input, 'composition') || 'the page', code: false };
    case 'iron_help': return { verb: running ? 'Checking the Iron guide' : 'Checked the Iron guide', subject: field(input, 'name', 'query'), code: false };
    case 'iron_undo': return { verb: running ? 'Undoing the last change' : 'Undid the last change', subject: '', code: false };
  }
  const words = tool.replaceAll('_', ' ');
  return { verb: mcp ? `${mcp[1]} · ${words}` : words, subject: field(input, 'description', 'command', 'file_path', 'path', 'pattern', 'url', 'query', 'prompt', 'title', 'name'), code: false };
}

/** What to show of a call's input: its command, script or file text, else the arguments as JSON. */
export function toolInput(input: unknown): string {
  if (typeof input === 'string') return input;
  if (!input || typeof input !== 'object') return '';
  const record = input as Record<string, unknown>;
  for (const key of ['command', 'script']) if (typeof record[key] === 'string') return record[key] as string;
  return JSON.stringify(input, null, 2);
}

/** A folder as people write it: `Home folder`, `~/projects/optics`. */
export function shortPath(path: string, home: string): string {
  if (home && path === home) return 'Home folder';
  return home && path.startsWith(`${home}/`) ? `~${path.slice(home.length)}` : path;
}

/** `8s`, `1m 5s`, `2h 3m`. */
export function duration(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return `${s}s`;
  if (s < 3600) return s % 60 ? `${Math.floor(s / 60)}m ${s % 60}s` : `${s / 60}m`;
  const m = Math.floor((s % 3600) / 60);
  return m ? `${Math.floor(s / 3600)}h ${m}m` : `${Math.floor(s / 3600)}h`;
}

/** `now`, `5m`, `3h`, `2d`: how long ago, for a list of chats. */
export function ago(at: number, now = Date.now()): string {
  const m = Math.floor((now - at) / 60_000);
  if (m < 1) return 'now';
  if (m < 60) return `${m}m`;
  if (m < 1440) return `${Math.floor(m / 60)}h`;
  return `${Math.floor(m / 1440)}d`;
}
