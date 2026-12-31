/**
 * The narrative editor (plans/specs/narrative-panel.md §3): ProseMirror over
 * one narrative, kept in step with the store in both directions.
 *
 * - **Editor → store.** Edits mark the editor dirty; after a 400 ms pause
 *   the editor's blocks are diffed against the last store read and sent as
 *   one `narrative_edit` (one transaction, one undo step). A block the editor
 *   made carries a temporary id (`~n`) until the store's id comes back.
 * - **Store → editor.** When a block or label changes the narrative is read
 *   again and changed blocks are replaced in place, keeping the cursor; a
 *   change of order or count replaces the document, keeping the cursor by
 *   block and offset. While local edits are unsent, the read waits.
 * - **Undo** is the store's: Cmd+Z sends what is pending, then undoes.
 *
 * Mentions (`#` opens a menu the panel draws), live values (atoms whose text
 * comes from `narrative_value`) and view blocks (a header that shows the
 * composition) are node views and decorations here; the panel owns the
 * menus and the layout.
 */
import { EditorState, Plugin, TextSelection, type Command, type Transaction } from 'prosemirror-state';
import { Decoration, DecorationSet, EditorView, type NodeView } from 'prosemirror-view';
import { keymap } from 'prosemirror-keymap';
import { baseKeymap, setBlockType, toggleMark } from 'prosemirror-commands';
import { InputRule, inputRules, textblockTypeInputRule } from 'prosemirror-inputrules';
import type { Node as PMNode, NodeType } from 'prosemirror-model';
import { mount, unmount } from 'svelte';
import ChevronRight from '@lucide/svelte/icons/chevron-right';
import type { NarrativeCame, NarrativeCameReply, NarrativeChange, NarrativeEditReply, NarrativeQuiet, NarrativeReadReply, NarrativeStep } from '../runtime/protocol.generated';
import { schema, nodeName, inDocument } from './schema';
import { blockOf, diff, isTemp, nodeOf, sameContent, valueExpr, type Edit, type Said, type StoredBlock } from './convert';

export interface NarrativeHost {
  read(source: string): Promise<NarrativeReadReply>;
  edit(source: string, edits: Edit[], steps: Said[], label: string): Promise<NarrativeEditReply>;
  watch(expression: string, render: (value: string) => void): () => void;
  undo(): void;
  redo(): void;
  probe(node: string, action: 'hover' | 'unhover' | 'select'): void;
  showView(show: string, focus: string): void;
  /** Read a step: from what stood before it ('play'), or from where the page stands ('on'). */
  go(source: string, step: string, how: 'play' | 'on'): Promise<NarrativeCameReply>;
  /** Stand `far` through a step, at once. None: before the first. */
  at(source: string, step: string, far: number): Promise<NarrativeCameReply>;
  /** A change is done with this step, or goes back in it. */
  end(source: string, change: string, step: string): Promise<unknown>;
  /** Show what a step is about. */
  show(came: NarrativeCame): void;
  /** `source` is not read any more; if another is by now, that goes on. */
  stop(source: string): void;
  /** What a view block calls the composition `show` names by id or name. */
  viewName(show: string): string;
  /** Which document this is. */
  document(): string;
}

/** Steps `start` up to `end`, as a chapter or a paragraph has them. */
export type Part = { title: string; level: number; start: number; end: number };

/** The `#…` being typed, for the mention menu: replace `from..to`. */
export interface MentionQuery {
  from: number;
  to: number;
  query: string;
  left: number;
  bottom: number;
}

/** Where the cursor is, for the composer ("writes at cursor, §3"). */
export interface CursorInfo {
  block: string | null;
  index: number;
  heading: string;
  selection: string;
}

const PAUSE_MS = 400;
/** The text that has the page: the one that asked for a step last. There is one reader at a time, in the store as here. */
let reader: NarrativeEditor | null = null;
const open = new Set<NarrativeEditor>();
/** Ids for what is made here, until the store gives its own: no two alike, also in what is copied from one text to another. */
let made = 0;
const temp = () => `~${++made}`;
/** The ids it gave: also for who has a copy. */
const minted: Record<string, string> = {};

export class NarrativeEditor {
  readonly view: EditorView;
  /** What the store has, as last read or sent. */
  private stored: StoredBlock[] = [];
  private timer: ReturnType<typeof setTimeout> | null = null;
  private inflight: Promise<void> | null = null;
  private dirty = false;
  private wantRefresh = false;
  /** The steps made here, until the store has them. */
  private made: Said[] = [];
  private valueViews = new Map<Element, ValueView>();
  private visible = new IntersectionObserver(entries => {
    if (!this.watching) return;
    for (const entry of entries) this.valueViews.get(entry.target)?.show(entry.isIntersecting);
  });
  private watching = false;
  private destroyed = false;
  /** Mention targets' names and whether they are gone, from the last read. */
  labels = new Map<string, { label: string; stale: boolean }>();
  /** The composition a view block last showed, for its highlight. */
  shown = '';
  /** Which step the reader has come to, from 0; -1: none yet. */
  here = -1;
  /** How far through that step, from 0 to 1, and how many seconds it takes to get there. */
  far = { to: 0, in: 0 };
  steps: NarrativeStep[] = [];
  changes: NarrativeChange[] = [];
  /** The steps without words, and where they stand. */
  private quiet: NarrativeQuiet[] = [];
  private dots: number[] = [];
  /** Where what was typed last begins, if the cursor has not gone elsewhere since. */
  private fresh: number | null = null;
  /** Which steps are gone, though words still link to them. */
  private gone = new Set<string>();
  private scrub: { x: number; y: number; on: boolean } | null = null;
  /** The steps were read again, or the reader has come to another place. */
  onSteps: () => void = () => {};
  /** Blocks a model turn changed, marked until reviewed. */
  private changed = new Set<string>();
  onMention: (q: MentionQuery | null) => void = () => {};
  /** Keys while the mention menu is open: return true to take the key. */
  mentionKeys: ((e: KeyboardEvent) => boolean) | null = null;
  onCursor: (c: CursorInfo) => void = () => {};
  onStatus: (s: { pending: boolean; error: string; version: number; blocks: number }) => void = () => {};
  private version = 0;
  /** The narrative's id: `source` may be its name, which can be another. */
  private id = '';
  private error = '';

  constructor(mount: HTMLElement, readonly host: NarrativeHost, public source: string) {
    const editor = this;
    inDocument(host.document());
    open.add(this);
    const state = EditorState.create({
      doc: schema.nodes.doc.create(null, [schema.nodes.paragraph.create()]),
      plugins: [
        // The mention menu's keys come before every keymap (Enter picks).
        new Plugin({ props: { handleKeyDown: (_v, e) => !!this.mentionKeys?.(e) } }),
        inputRules({ rules: rules() }),
        keymap({
          'Mod-z': () => (this.historyStep('undo'), true),
          'Mod-Shift-z': () => (this.historyStep('redo'), true),
          'Mod-y': () => (this.historyStep('redo'), true),
          'Mod-b': toggleMark(schema.marks.strong),
          'Mod-i': toggleMark(schema.marks.em),
          'Mod-e': toggleMark(schema.marks.code),
          Backspace: (s, d, v) => this.takeDot(s) || toParagraphAtStart(s, d, v) || leaveView(s, d, v),
        }),
        keymap(baseKeymap),
        tempIds(temp),
        new Plugin({
          props: {
            transformPastedHTML: (html) => (inDocument(host.document()), html),
            decorations: (s) => mentionDecorations(s.doc, this.labels, this.shown, this.changed, this.stepDecorations(s.doc)),
            handleDOMEvents: {
              copy: () => (inDocument(host.document()), false),
              cut: () => (inDocument(host.document()), false),
              // What is done next, elsewhere, comes after what was typed.
              blur: () => { void this.flush(); return false; },
              mouseover: (_v, e) => {
                const t = (e.target as HTMLElement).closest?.('.nb-mention') as HTMLElement | null;
                if (t?.dataset.target) this.host.probe(t.dataset.target, 'hover');
                return false;
              },
              mouseout: (_v, e) => {
                const t = (e.target as HTMLElement).closest?.('.nb-mention') as HTMLElement | null;
                if (t) this.host.probe('', 'unhover');
                return false;
              },
              pointerdown: (_v, e) => {
                const on = (e.target as HTMLElement).closest?.('.nb-far');
                this.scrub = on && e.button === 0 && !(e.shiftKey || e.metaKey || e.ctrlKey || e.altKey) ? { x: e.clientX, y: e.clientY, on: false } : null;
                return false;
              },
              // A press on a step's words plays them, and a drag along them goes through them: it selects no text.
              // The second press of a double click does, as everywhere.
              mousedown: (_v, e) => {
                if (!this.scrub || e.detail > 1) return this.scrub = null, false;
                e.preventDefault();
                const move = (x: PointerEvent) => this.drag(x), up = (x: PointerEvent) => {
                  for (const [k, f] of [['pointermove', move], ['pointerup', up], ['pointercancel', up]] as const) window.removeEventListener(k, f);
                  this.released(x);
                };
                for (const [k, f] of [['pointermove', move], ['pointerup', up], ['pointercancel', up]] as const) window.addEventListener(k, f);
                return true;
              },
              click: (_v, e) => {
                const t = (e.target as HTMLElement).closest?.('.nb-mention') as HTMLElement | null;
                if (t?.dataset.target && (e.metaKey || e.ctrlKey || e.altKey)) this.host.probe(t.dataset.target, 'select');
                return false;
              },
            },
          },
        }),
      ],
    });
    this.view = new EditorView(mount, {
      state,
      nodeViews: {
        value: (node) => new ValueView(node, editor),
        view: (node, view, getPos) => new ViewBlockView(node, view, getPos as () => number, editor),
      },
      dispatchTransaction(tr: Transaction) {
        const view = this as unknown as EditorView;
        const state = view.state.apply(tr), mine = !tr.getMeta('fromStore');
        if (tr.docChanged && (mine || editor.fresh !== null)) editor.fresh = tr.mapping.map(editor.fresh ?? view.state.selection.from, -1);
        else if (mine && tr.selectionSet) editor.fresh = null;
        // They go along with what is typed, until the store says anew where they stand.
        editor.dots = tr.getMeta('read') ? editor.standing(state.doc) : editor.dots.map((d) => tr.mapping.map(d, -1));
        view.updateState(state);
        if (mine && tr.docChanged) editor.touched();
        editor.afterUpdate();
      },
    });
  }

  destroy() {
    this.destroyed = true;
    open.delete(this);
    if (reader === this) {
      // Another panel with the same text goes on with it.
      reader = [...open].find((e) => e.id && e.id === this.id) ?? null;
      if (!reader) this.host.stop(this.id || this.source);
    }
    if (this.timer) clearTimeout(this.timer);
    this.visible.disconnect();
    this.view.destroy();
  }

  // ---- store → editor ------------------------------------------------

  /** Accept a subscription update, or reread after sending local edits. */
  async refresh(reply?: NarrativeReadReply): Promise<void> {
    if (this.destroyed) return;
    if (this.dirty || this.inflight) {
      this.wantRefresh = true;
      return;
    }
    let r: NarrativeReadReply;
    try {
      r = reply ?? await this.host.read(this.source);
    } catch {
      // No engine session yet (or a restart): the next document change reads.
      return;
    }
    if (this.destroyed) return;
    if (this.dirty || this.inflight) {
      this.wantRefresh = true;
      return;
    }
    if (!r.ok) {
      this.error = r.error;
      this.steps = this.changes = this.quiet = [];
      this.here = -1;
      this.status();
      this.onSteps();
      return;
    }
    this.error = '';
    this.version = r.version;
    this.id = r.id;
    this.stored = r.blocks;
    this.steps = r.steps;
    this.changes = r.changes;
    this.quiet = r.quiet;
    // An edit may have moved the words the reader is at. While another text is read, this is where one was in it.
    if (r.at) this.stands(r.at.n, r.at.far, 0);
    else this.here = Math.min(this.here, this.steps.length - 1);
    this.labels.clear();
    this.gone = new Set(r.blocks.flatMap((b) => b.marks.filter((m) => m.type === 'go' && m.stale).map((m) => m.target!)));
    for (const b of r.blocks) for (const m of b.marks) if (m.target && m.label !== undefined) this.labels.set(m.target, { label: m.label, stale: !!m.stale });
    this.reconcile(r.blocks);
    this.status();
    this.onSteps();
  }

  private reconcile(blocks: StoredBlock[]) {
    const doc = this.view.state.doc;
    const tr = this.view.state.tr;
    const here: { node: PMNode; pos: number }[] = [];
    doc.forEach((node, pos) => here.push({ node, pos }));
    const same = here.length === blocks.length && here.every((h, i) => h.node.attrs.id === blocks[i].id);
    if (same) {
      for (let i = blocks.length - 1; i >= 0; i--) {
        const { node, pos } = here[i];
        if (!sameContent(blockOf(node), blocks[i]) || node.type.name !== nodeName(blocks[i].kind) || (node.attrs.show ?? '') !== (blocks[i].show ?? '') || (node.attrs.focus ?? '') !== (blocks[i].focus ?? '')) {
          tr.replaceWith(pos, pos + node.nodeSize, nodeOf(schema, blocks[i]));
        }
      }
    } else {
      const head = this.view.state.selection.$head;
      const at = head.depth > 0 ? doc.child(head.index(0)).attrs.id : null;
      const offset = head.parentOffset;
      const nodes = blocks.length ? blocks.map((b) => nodeOf(schema, b)) : [schema.nodes.paragraph.create()];
      tr.replaceWith(0, doc.content.size, nodes);
      let target = -1;
      tr.doc.forEach((n, pos) => {
        if (target < 0 && at && n.attrs.id === at) target = pos + 1 + Math.min(offset, n.content.size);
      });
      if (target >= 0) tr.setSelection(TextSelection.near(tr.doc.resolve(target)));
    }
    this.view.dispatch(tr.setMeta('fromStore', true).setMeta('read', true));
  }

  // ---- editor → store ------------------------------------------------

  private touched() {
    this.dirty = true;
    this.status();
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.flush(), PAUSE_MS);
  }

  /** Send what is unsent now (a pause, Cmd+Z, leaving the panel). */
  async flush(): Promise<void> {
    if (this.timer) {
      clearTimeout(this.timer);
      this.timer = null;
    }
    while (this.inflight) await this.inflight;
    if (!this.dirty) return;
    this.dirty = false;
    const editorBlocks: { id: string | null; content: ReturnType<typeof blockOf> }[] = [];
    this.view.state.doc.forEach((n) => editorBlocks.push({ id: minted[n.attrs.id] ?? n.attrs.id, content: this.known(blockOf(n)) }));
    const { edits, keys } = diff(this.stored, editorBlocks);
    // In the order of the text, for that is where they go.
    const steps = edits.length ? editorBlocks.flatMap((b) => [b.content.step, ...b.content.marks.map((m) => m.target)]).flatMap((k) => this.made.filter((s) => s.key === k)).filter((s, i, all) => all.indexOf(s) === i) : [];
    if (!edits.length) {
      if (this.wantRefresh) {
        this.wantRefresh = false;
        await this.refresh();
      }
      this.status();
      return;
    }
    this.inflight = (async () => {
      let unsent = false;
      const r = await this.host.edit(this.source, edits, steps, 'edit narrative').catch((e) => {
        // Not sent (no session): keep the edits for the next pause. A refusal
        // from the store instead shows the store's state again (the read below).
        unsent = true;
        return { ok: false as const, error: String(e) };
      });
      if (unsent) this.dirty = true;
      if (r.ok) {
        Object.assign(minted, r.minted);
        this.made = this.made.filter((s) => !steps.includes(s));
        this.stored = editorBlocks.map((b, i) => ({ ...this.known(b.content), id: minted[keys.get(i) ?? ''] ?? b.id ?? '' }));
        if (!this.destroyed) this.assignIds();
      }
      this.error = r.ok ? '' : r.error;
      if (!r.ok) console.warn('[narrative] edit refused:', r.error, edits);
    })();
    try {
      await this.inflight;
    } finally {
      this.inflight = null;
    }
    this.wantRefresh = false;
    await this.refresh();
  }

  /** The same with the ids that the store has given. */
  private known<B extends { step?: string; marks: StoredBlock['marks'] }>(b: B): B {
    const id = (k?: string) => (k && minted[k]) || k;
    return { ...b, ...(b.step && { step: id(b.step) }), marks: b.marks.map((m) => (m.type === 'go' ? { ...m, target: id(m.target) } : m)) };
  }

  private assignIds() {
    const tr = this.view.state.tr;
    this.view.state.doc.forEach((n, pos) => {
      const { id, step } = n.attrs as { id: string | null; step?: string };
      if ((id && minted[id]) || (step && minted[step])) tr.setNodeMarkup(pos, undefined, { ...n.attrs, id: minted[id ?? ''] ?? id, ...(step && { step: minted[step] ?? step }) });
    });
    for (const l of links(this.view.state.doc)) if (minted[l.step]) tr.removeMark(l.from, l.to, schema.marks.go.create({ target: l.step })).addMark(l.from, l.to, schema.marks.go.create({ target: minted[l.step] }));
    if (tr.docChanged) this.view.dispatch(tr.setMeta('fromStore', true));
  }

  private async historyStep(which: 'undo' | 'redo') {
    await this.flush();
    if (which === 'undo') this.host.undo();
    else this.host.redo();
  }

  private status() {
    let n = 0;
    this.view?.state.doc.forEach(() => n++);
    this.onStatus({ pending: this.dirty || !!this.inflight, error: this.error, version: this.version, blocks: n });
  }

  // ---- what the panel drives -----------------------------------------

  private afterUpdate() {
    const s = this.view.state;
    const $h = s.selection.$head;
    // The mention menu: `#` and a word right before the cursor.
    let q: MentionQuery | null = null;
    if (s.selection.empty && $h.parent.isTextblock && $h.parent.type !== schema.nodes.code_block) {
      const before = $h.parent.textBetween(0, $h.parentOffset, undefined, '￼');
      const m = /(?:^|\s)#([\p{L}\p{N}_ -]{0,30})$/u.exec(before);
      if (m && !/\s$/.test(m[1]) && !m[1].includes('  ')) {
        const coords = this.view.coordsAtPos($h.pos);
        q = { from: $h.pos - m[1].length - 1, to: $h.pos, query: m[1], left: coords.left, bottom: coords.bottom };
      }
    }
    this.onMention(q);
    const index = $h.depth > 0 ? $h.index(0) : 0;
    let heading = '';
    s.doc.forEach((n, _p, i) => {
      if (i <= index && n.type === schema.nodes.heading) heading = n.textContent;
    });
    this.onCursor({
      block: $h.depth > 0 ? (s.doc.child(index).attrs.id ?? null) : null,
      index,
      heading,
      selection: s.selection.empty ? '' : s.doc.textBetween(s.selection.from, s.selection.to, '\n'),
    });
  }

  /** Replace the `#query` with a mention of `target` reading `label`; of a clip, with words that play the page's time up to its end. */
  insertMention(q: MentionQuery, target: string, label: string, type?: string | null) {
    const key = temp(), around = this.view.state.doc.resolve(q.from).marks().findLast((m) => m.type === schema.marks.go);
    if (type === 'clip') this.made.push({ key, sets: [{ what: 'time', to: target }], ...(around && { within: around.attrs.target as string }) });
    const mark = type === 'clip' ? schema.marks.go.create({ target: key }) : schema.marks.mention.create({ target });
    const tr = this.view.state.tr.replaceWith(q.from, q.to, [schema.text(label, [mark]), schema.text(' ')]);
    tr.setSelection(TextSelection.create(tr.doc, q.from + label.length + 1));
    this.labels.set(target, { label, stale: false });
    this.view.dispatch(tr);
    this.view.focus();
  }

  /** A live value of `leaf` (`#4.size.w`) at the cursor. */
  insertValue(target: string, unit: string | null, digits: number | null) {
    const node = schema.nodes.value.create({ target, unit, digits });
    this.view.dispatch(this.view.state.tr.replaceSelectionWith(node, true));
    this.view.focus();
    void this.flush();
  }

  /** Make the cursor's block `kind` (the toolbar). */
  setKind(kind: string, attrs: Record<string, unknown> = {}) {
    const type = schema.nodes[nodeName(kind)];
    if (!type) return;
    const cmd = setBlockType(type, attrs);
    cmd(this.view.state, this.view.dispatch);
    this.view.focus();
  }

  /** A view block after the cursor's block, showing `show`. */
  insertViewBlock(show: string, caption: string) {
    const s = this.view.state;
    const $h = s.selection.$head;
    const end = $h.depth > 0 ? $h.after(1) : s.doc.content.size;
    const step = temp();
    this.made.push({ key: step, show });
    const node = schema.nodes.view.create({ step, show }, caption ? schema.text(caption) : undefined);
    this.view.dispatch(s.tr.insert(end, node));
    this.view.focus();
  }

  toggle(mark: 'strong' | 'em' | 'code') {
    toggleMark(schema.marks[mark])(this.view.state, this.view.dispatch);
    this.view.focus();
  }

  /** Scroll a block into view and put the cursor at its end. */
  reveal(id: string) {
    let pos = -1;
    this.view.state.doc.forEach((n, p) => {
      if (n.attrs.id === id) pos = p + n.nodeSize - 1;
    });
    if (pos < 0) return;
    this.view.dispatch(this.view.state.tr.setSelection(TextSelection.near(this.view.state.doc.resolve(pos))).scrollIntoView().setMeta('fromStore', true));
  }

  /** The view blocks' DOM, for the panel's scroll-to-top observer. */
  viewBlocks(): HTMLElement[] {
    return [...this.view.dom.querySelectorAll<HTMLElement>('.nb-view')];
  }

  /** The words of the steps on the screen, by the step. One with other marks in it stands in several parts; one without words has its mark. */
  parts(): HTMLElement[][] {
    const out: HTMLElement[][] = [];
    for (const el of this.view.dom.querySelectorAll<HTMLElement>('[data-step]')) (out[+el.dataset.step!] ??= []).push(el);
    return out;
  }
  /** The chapters and paragraphs that have steps in them, from the first of these in the line to the last. */
  outline(): Part[] {
    const out: Part[] = [], open: Part[] = [], n = this.numbers(), has = new Map<number, number[]>();
    // Where it is told first.
    for (const l of links(this.view.state.doc)) if (n.has(l.step)) { has.set(l.block, [...(has.get(l.block) ?? []), n.get(l.step)!]); n.delete(l.step); }
    const none = { start: Infinity, end: 0 };
    this.view.state.doc.forEach((b, _pos, i) => {
      if (b.type === schema.nodes.heading) {
        while (open.length && open.at(-1)!.level >= b.attrs.level) open.pop();
        const p = { title: b.textContent, level: b.attrs.level as number, ...none };
        open.push(p); out.push(p);
      }
      const all = has.get(i);
      if (!all) return;
      const p = { title: b.textContent, level: 7, start: Math.min(...all), end: Math.max(...all) + 1 };
      out.push(p);
      for (const o of open) { o.start = Math.min(o.start, p.start); o.end = Math.max(o.end, p.end); }
    });
    return out.filter((p) => p.end > p.start);
  }
  /** Each step that takes its time, and which it is. */
  private numbers(): Map<string, number> { return new Map(this.steps.map((s, i) => [s.id, i])); }
  /** The beginning of a step is the end of the one before. */
  private stands(n: number, far: number, seconds: number) {
    this.here = far > 0 || n < 0 ? n : n - 1;
    this.far = { to: far || 1, in: seconds };
  }
  private came(n: number, far: number, seconds: number) {
    for (const e of open) if (e === this || (this.id && e.id === this.id)) {
      e.stands(n, far, seconds);
      e.view.dispatch(e.view.state.tr.setMeta('fromStore', true));
      e.onSteps();
    }
  }
  /** Whether this text has the page. */
  get reads() { return reader === this; }

  /** Read a step. It goes on from where the picture stands when the reader is quicker than it. */
  async go(n: number, how: 'play' | 'on'): Promise<number | undefined> {
    if (n < 0 || n >= this.steps.length || this.destroyed) return;
    reader = this;
    const r = await this.host.go(this.source, this.steps[n].id, how);
    if (!r.ok || !this.reads || !r.at) return;
    this.came(r.at.n, r.at.far, r.seconds);
    this.host.show(r);
    return r.seconds;
  }
  /** Stand part of the way through a step, or before the first (-1). */
  stand(n: number, far = 1, show = true) { return this.standAt(this.steps[n]?.id ?? '', far, show); }
  /** Of a step by its id: also of one that takes no time. */
  private async standAt(step: string, far = 1, show = true) {
    if (this.destroyed) return;
    reader = this;
    const r = await this.host.at(this.source, step, far);
    if (!r.ok || !this.reads) return;
    this.came(r.at?.n ?? 0, r.at?.far ?? 0, 0);
    if (show) this.host.show(r);
  }

  /** Where in the text a pointer is, as a step and how far along its words: past a step and before the next, at its end. */
  private along(x: number, y: number): { n: number; far: number } {
    let at = { n: 0, far: 0 };
    // One link after another as they stand, whatever the order of their steps.
    const all = new Map<string, Element[]>();
    for (const el of this.view.dom.querySelectorAll<HTMLElement>('[data-link]')) all.set(el.dataset.link!, [...(all.get(el.dataset.link!) ?? []), el]);
    for (const parts of all.values()) {
      const lines = parts.flatMap((p) => [...p.getClientRects()]), whole = lines.reduce((w, r) => w + r.width, 0), n = +(parts[0] as HTMLElement).dataset.step!;
      let gone = 0;
      for (const r of lines) {
        if (r.bottom + 3 < y || (r.top - 3 <= y && r.left <= x)) at = { n, far: Math.min(1, (gone + Math.min(r.width, r.bottom + 3 < y ? r.width : x - r.left)) / (whole || 1)) };
        gone += r.width;
      }
    }
    return at;
  }
  private wanted: { n: number; far: number } | null = null;
  private drag(e: PointerEvent) {
    const s = this.scrub;
    if (!s) return;
    if (!s.on && Math.hypot(e.clientX - s.x, e.clientY - s.y) < 4) return;
    if (!s.on) this.view.dom.classList.add('nb-scrubbing');
    s.on = true;
    const idle = !this.wanted;
    this.wanted = this.along(e.clientX, e.clientY);
    // One at a time: the newest place goes when the last one has been drawn.
    if (idle) void (async () => {
      for (let last = -1; this.wanted && !this.destroyed;) {
        const w = this.wanted;
        await this.stand(w.n, w.far, w.n !== last);
        last = w.n;
        if (this.wanted === w) this.wanted = null;
      }
    })();
  }
  private released(e: PointerEvent) {
    const s = this.scrub;
    this.scrub = null;
    this.view.dom.classList.remove('nb-scrubbing');
    if (!s || s.on || e.type !== 'pointerup') return;
    const at = this.view.posAtCoords({ left: e.clientX, top: e.clientY });
    if (at) this.view.dispatch(this.view.state.tr.setSelection(TextSelection.near(this.view.state.doc.resolve(at.pos))));
    this.view.focus();
    void this.go(this.along(e.clientX, e.clientY).n, 'play');
  }

  /** The end of a change is pulled to a step: what is typed is sent first. */
  async until(change: string, step: string) {
    await this.flush();
    await this.host.end(this.source, change, step);
  }

  private stepDecorations(doc: PMNode): Decoration[] {
    const out: Decoration[] = [], numbers = this.numbers();
    const told = (n: number) => { const it = this.steps[n]; return it.errors.length ? it.errors.join('\n') : `${it.says ? `${it.says}\n` : ''}Press to play, drag along the words to go through it`; };
    links(doc).forEach((l, i) => {
      const n = numbers.get(l.step);
      if (n === undefined) { out.push(Decoration.inline(l.from, l.to, this.gone.has(l.step) ? { class: 'nb-stale', title: 'This step is gone' } : { class: 'nb-outer' })); return; }
      const wrong = this.steps[n].errors.length, whole = l.to - l.from, s = n === this.here ? this.far.in : 0;
      // The line under the words fills as they are read, one part after another.
      doc.nodesBetween(l.from, l.to, (node, pos) => {
        if (!node.isInline) return;
        const gone = pos - l.from, far = n < this.here ? 1 : n > this.here ? 0 : Math.max(0, Math.min(1, (this.far.to * whole - gone) / node.nodeSize));
        out.push(Decoration.inline(pos, pos + node.nodeSize, {
          'data-step': String(n), 'data-link': String(i),
          class: ['nb-far', wrong && 'nb-stale', n === this.here && 'nb-here', n < this.here && 'nb-past'].filter(Boolean).join(' '),
          style: `--far:${far.toFixed(3)};--far-in:${(s * node.nodeSize / whole).toFixed(2)}s;--far-after:${(s * gone / whole).toFixed(2)}s`,
          title: told(n),
        }));
      });
    });
    // One without words is a dot behind the words of the one before it.
    this.quiet.forEach((q, i) => {
      const n = numbers.get(q.step) ?? -1, page = q.show && this.host.viewName(q.show), at = this.dots[i];
      if (n < 0 && !page || at === undefined || at > doc.content.size) return;
      const title = `${page ? `Shows ${page} from here on` : told(n)}. ${q.other !== null ? `Told in “${q.other}”` : 'Backspace deletes it'}`;
      out.push(Decoration.widget(at, () => {
        const dot = document.createElement('span');
        dot.title = title;
        dot.className = 'nb-quiet';
        if (page) {
          dot.classList.add('nb-turn');
          dot.onclick = () => { this.host.showView(q.show!, ''); void this.standAt(q.step, 1, false); };
        } else {
          dot.classList.add(...['nb-far', this.steps[n].errors.length && 'nb-stale', n === this.here && 'nb-here', n < this.here && 'nb-past'].filter((c) => !!c) as string[]);
          Object.assign(dot.dataset, { step: String(n), link: `q${i}` });
        }
        return dot;
      }, { side: -1, key: `${q.step} ${n} ${Math.sign(n - this.here)} ${title}` }));
    });
    return out;
  }
  /** Where each step without words stands in `doc`, which is as the store has it. */
  private standing(doc: PMNode): number[] {
    const blocks: number[] = [];
    doc.forEach((_b, pos) => blocks.push(pos));
    return this.quiet.map((q) => {
      const pos = blocks[q.block] ?? 0;
      return pos + 1 + Math.min(q.at, doc.nodeAt(pos)?.content.size ?? 0);
    });
  }
  /** Backspace behind a dot deletes the step, as it does a letter; but not one that another text has words for. What was just typed goes first, a letter or a
   *  line, on whichever side of the dot it has come to stand. */
  private takeDot(s: EditorState): boolean {
    const { head } = s.selection;
    if (this.fresh !== null && head > this.fresh) return false;
    const mine = (q: NarrativeQuiet, i: number) => this.dots[i] === head && q.other === null && (q.show !== null || this.numbers().has(q.step));
    const i = s.selection.empty ? this.quiet.findLastIndex(mine) : -1, q = this.quiet[i];
    if (!q) return false;
    // Gone at once here: the next press is for what stands before it.
    this.quiet = this.quiet.filter((x) => x !== q);
    this.dots.splice(i, 1);
    this.view.dispatch(s.tr.setMeta('fromStore', true));
    void (async () => {
      await this.flush();
      await this.host.edit(this.source, [{ op: 'delete', id: q.step }], [], 'delete step');
      // Another text may have words for it by now: then it is there again.
      await this.refresh();
    })();
    return true;
  }

  /** The stored blocks as last read (for reviews of a model turn). */
  storedBlocks(): StoredBlock[] {
    return this.stored.map((b) => ({ ...b, marks: b.marks.map((m) => ({ ...m })) }));
  }

  /** Mark blocks in the editor (a model turn's changes) until cleared. */
  highlight(ids: Set<string>) {
    this.changed = new Set(ids);
    this.view.dispatch(this.view.state.tr.setMeta('fromStore', true));
  }

  watchValues(on: boolean) {
    this.watching = on;
    if (!on) {
      this.visible.disconnect();
      this.visible.takeRecords();
    }
    for (const v of this.valueViews.values()) {
      if (on) this.visible.observe(v.dom);
      else v.show(false);
    }
  }
  registerValue(v: ValueView) {
    this.valueViews.set(v.dom, v);
    if (this.watching) this.visible.observe(v.dom);
  }
  unregisterValue(v: ValueView) {
    this.visible.unobserve(v.dom);
    this.valueViews.delete(v.dom);
    v.show(false);
  }
  /** Show a view block's page, as it stands there in the text; when the text scrolls past it, only if the reader is not further. */
  showView(show: string, focus: string, el?: HTMLElement, pressed = false) {
    this.shown = show;
    this.host.showView(show, focus);
    // Its step takes no time: it stands before so many that do.
    const step = this.stored.find((b) => b.id === el?.dataset.block);
    if (step?.step && (pressed || this.here < (step.at ?? 0))) void this.standAt(step.step, 1, false);
    this.view.dispatch(this.view.state.tr.setMeta('fromStore', true));
  }
}

/** A live value: an atom whose text is the formatted value. */
class ValueView implements NodeView {
  dom: HTMLElement;
  private stop?: () => void;
  private expression = '';
  constructor(private node: PMNode, private editor: NarrativeEditor) {
    this.dom = document.createElement('span');
    this.dom.className = 'nb-value';
    this.update(node);
    editor.registerValue(this);
  }
  show(on: boolean) {
    if (on && !this.stop) {
      this.stop = this.editor.host.watch(this.expression, text => this.dom.textContent = text);
    } else if (!on) {
      this.stop?.();
      this.stop = undefined;
    }
  }
  update(node: PMNode) {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.dom.title = this.dom.dataset.target = node.attrs.target;
    const expr = valueExpr(node.attrs as { target: string; unit: string | null; digits: number | null });
    if (this.expression !== expr) {
      const shown = !!this.stop;
      this.show(false);
      this.expression = expr;
      this.dom.textContent = '…';
      this.show(shown);
    }
    return true;
  }
  destroy() {
    this.editor.unregisterValue(this);
  }
  ignoreMutation() {
    return true;
  }
}

/** A view block: a header that shows its composition, and an editable caption.
 *  The header wears the disclosure look (`.ui-disclosure-trigger`): a Lucide
 *  chevron, then the label. */
class ViewBlockView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  private header: HTMLButtonElement;
  private label: HTMLSpanElement;
  private chevron: ReturnType<typeof mount>;
  constructor(private node: PMNode, _view: EditorView, _getPos: () => number, private editor: NarrativeEditor) {
    this.dom = document.createElement('div');
    this.dom.className = 'nb-view';
    this.header = document.createElement('button');
    this.header.className = 'nb-view-header ui-disclosure-trigger';
    this.header.contentEditable = 'false';
    this.header.type = 'button';
    this.header.addEventListener('mousedown', (e) => e.preventDefault());
    this.header.addEventListener('click', () => this.editor.showView(this.node.attrs.show, this.node.attrs.focus, this.dom, true));
    this.chevron = mount(ChevronRight, { target: this.header, props: { size: 12, strokeWidth: 1.75 } });
    this.label = document.createElement('span');
    this.header.append(this.label);
    this.contentDOM = document.createElement('div');
    this.contentDOM.className = 'nb-view-caption';
    this.dom.append(this.header, this.contentDOM);
    this.render();
  }
  private render() {
    const { show, focus } = this.node.attrs;
    this.dom.dataset.show = show;
    this.dom.dataset.block = this.node.attrs.id ?? '';
    this.dom.dataset.focus = focus;
    this.label.textContent = `Show ${show ? this.editor.host.viewName(show) : '(no composition)'}${focus ? ` at ${focus}` : ''}`;
  }
  destroy() {
    void unmount(this.chevron);
  }
  update(node: PMNode) {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.render();
    return true;
  }
  ignoreMutation(m: MutationRecord | { type: 'selection'; target: Node }) {
    return m.type !== 'selection' && !this.contentDOM.contains(m.target);
  }
}

/** Every top-level block has a unique id: new ones get a temporary one. */
function tempIds(next: () => string) {
  return new Plugin({
    appendTransaction(trs, _old, state) {
      if (!trs.some((t) => t.docChanged)) return null;
      const seen = new Set<string>();
      const tr = state.tr;
      state.doc.forEach((n, pos) => {
        const id = n.attrs.id as string | null;
        if (!id || seen.has(id)) tr.setNodeMarkup(pos, undefined, { ...n.attrs, id: next() });
        else seen.add(id);
      });
      if (!tr.docChanged) return null;
      const fromStore = trs.every((t) => t.getMeta('fromStore'));
      return fromStore ? tr.setMeta('fromStore', true) : tr;
    },
  });
}

/** Markdown-like shortcuts at the start of a block. */
function rules(): InputRule[] {
  const t = (re: RegExp, type: NodeType, attrs?: (m: RegExpMatchArray) => Record<string, unknown>) => textblockTypeInputRule(re, type, attrs);
  return [
    t(/^(#{1,6})\s$/, schema.nodes.heading, (m) => ({ level: m[1].length })),
    t(/^\s*([-+*])\s$/, schema.nodes.bullet),
    t(/^(\d+)\.\s$/, schema.nodes.ordered),
    t(/^>\s$/, schema.nodes.quote),
    t(/^```$/, schema.nodes.code_block),
  ];
}

/** Backspace at the start of a heading, item or quote makes it a paragraph. */
const toParagraphAtStart: Command = (state, dispatch) => {
  const { $head, empty } = state.selection;
  if (!empty || $head.parentOffset > 0 || $head.parent.type === schema.nodes.paragraph || $head.depth !== 1) return false;
  return setBlockType(schema.nodes.paragraph)(state, dispatch);
};

/** Backspace in an empty line behind a page takes the line, and not the page, also if that has no caption. */
const leaveView: Command = (state, dispatch) => {
  const { $head, empty } = state.selection, i = $head.index(0);
  if (!empty || $head.depth !== 1 || $head.parent.content.size || !i || state.doc.child(i - 1).type !== schema.nodes.view) return false;
  const at = $head.before(1), tr = state.tr.delete(at, $head.after(1));
  dispatch?.(tr.setSelection(TextSelection.near(tr.doc.resolve(at - 1), -1)));
  return true;
};

/** Where words link to a step, from first to last. One in a step stands behind it. */
function links(doc: PMNode): { step: string; block: number; from: number; to: number }[] {
  const out: ReturnType<typeof links> = [];
  doc.forEach((block, at, i) => {
    const here: typeof out = [];
    block.forEach((node, off) => {
      const from = at + 1 + off, to = from + node.nodeSize;
      for (const mark of node.marks) if (mark.type === schema.marks.go) {
        const on = here.find((l) => l.to === from && l.step === mark.attrs.target);
        if (on) on.to = to; else here.push({ step: mark.attrs.target, block: i, from, to });
      }
    });
    out.push(...here.sort((a, b) => a.from - b.from || b.to - a.to));
  });
  return out;
}

/** Stale mentions struck through; a mention reading its target's name as a chip. */
function mentionDecorations(doc: PMNode, labels: Map<string, { label: string; stale: boolean }>, shown: string, changed: Set<string>, decos: Decoration[]): DecorationSet {
  doc.forEach((node, pos) => {
    if (changed.has(node.attrs.id)) decos.push(Decoration.node(pos, pos + node.nodeSize, { class: 'nb-changed' }));
  });
  doc.descendants((node, pos) => {
    if (node.type === schema.nodes.view && shown && node.attrs.show === shown) decos.push(Decoration.node(pos, pos + node.nodeSize, { class: 'nb-view-shown' }));
    if (!node.isText) return;
    const m = node.marks.find((x) => x.type === schema.marks.mention);
    if (!m) return;
    const info = labels.get(m.attrs.target);
    const cls = [info?.stale ? 'nb-stale' : '', info && node.text === info.label ? 'nb-chip' : ''].filter(Boolean).join(' ');
    if (cls) decos.push(Decoration.inline(pos, pos + node.nodeSize, { class: cls, title: info?.stale ? `${m.attrs.target} no longer exists` : `${info?.label ?? ''} (${m.attrs.target})` }));
  });
  return DecorationSet.create(doc, decos);
}
