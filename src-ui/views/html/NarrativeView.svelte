<script lang="ts">
  // A narrative (source: its name or id, notation: narrative), the panel of
  // plans/specs/narrative-panel.md: the document (a ProseMirror editor over
  // the narrative's blocks, src-ui/narrative/editor.ts) and the
  // conversation, laid out in one of three modes (§4.1):
  //
  //   Authoring    the document fills the panel; a small composer below
  //   Hybrid       the document above, the conversation below
  //   Exploration  the conversation fills the panel; the document an outline
  //
  // The composer shows where the model will write ("at the cursor, after
  // §…", or "conversation only"); a model turn's changes to the narrative are
  // marked for review, each kept or reverted (§7 item 6).
  import { getContext, onDestroy, onMount, untrack } from "svelte";
  import { Button as BitsButton, DropdownMenu, ToggleGroup } from "bits-ui";
  import Pilcrow from "@lucide/svelte/icons/pilcrow";
  import Heading1 from "@lucide/svelte/icons/heading-1";
  import Heading2 from "@lucide/svelte/icons/heading-2";
  import List from "@lucide/svelte/icons/list";
  import ListOrdered from "@lucide/svelte/icons/list-ordered";
  import TextQuote from "@lucide/svelte/icons/text-quote";
  import Code from "@lucide/svelte/icons/code";
  import Bold from "@lucide/svelte/icons/bold";
  import Italic from "@lucide/svelte/icons/italic";
  import Variable from "@lucide/svelte/icons/variable";
  import SquareCode from "@lucide/svelte/icons/square-code";
  import Download from "@lucide/svelte/icons/download";
  import Upload from "@lucide/svelte/icons/upload";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import StepBack from "@lucide/svelte/icons/step-back";
  import StepForward from "@lucide/svelte/icons/step-forward";
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import Check from "@lucide/svelte/icons/check";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import type { Component } from "svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import TextInput from "../../lib/ui/TextInput.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";
  import BookOpen from "@lucide/svelte/icons/book-open";
  import SquarePlay from "@lucide/svelte/icons/square-play";
  import PenLine from "@lucide/svelte/icons/pen-line";
  import Rows2 from "@lucide/svelte/icons/rows-2";
  import MessagesSquare from "@lucide/svelte/icons/messages-square";
  import AgentPanel from '../../agent/AgentPanel.svelte';
  import { narrativeMode, type NarrativeMode as Mode } from '../../chat/conversation';
  import Select from "../../lib/ui/Select.svelte";
  import { controllerManager } from "../../controller-manager.svelte";
  import { titleOf, type ViewSpec } from "../views";
  import { showComposition } from "../workspace";
  import { telling } from "../../narrative/telling.svelte";
  import { NarrativeEditor, type CursorInfo, type MentionQuery } from "../../narrative/editor";
  import type { NarrativeReadReply } from "../../runtime/protocol.generated";

  let { spec, panel }: { spec: ViewSpec; panel?: string } = $props();

  const MODES = [
    { value: "authoring", label: "Authoring: the document, a small composer", icon: PenLine },
    { value: "hybrid", label: "Hybrid: the document above, the conversation below", icon: Rows2 },
    { value: "exploration", label: "Exploration: the conversation, the document an outline", icon: MessagesSquare },
  ] as const;

  const doc = controllerManager.docClient;
  const active = getContext<() => boolean>("iron-view-active") ?? (() => true);
  const panelOf = getContext<() => string>("iron-panel");
  // svelte-ignore state_referenced_locally
  const modeKey = `iron.narrative.mode.${panel ?? spec.source}`;
  let mode: Mode = $state((() => {
    try {
      return narrativeMode(localStorage.getItem(modeKey));
    } catch {
      return "authoring";
    }
  })());
  $effect(() => {
    try {
      localStorage.setItem(modeKey, mode);
    } catch {
      // storage unavailable
    }
  });

  // Session-only split, independent of the document and preserved across modes.
  let body: HTMLDivElement;
  let documentShare = $state(0.6);
  let resizingChat = $state(false);
  function resizeChat(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    resizingChat = true;
    const move = (e: PointerEvent) => {
      const rect = body.getBoundingClientRect();
      documentShare = Math.max(0.18, Math.min(0.78, (e.clientY - rect.top) / rect.height));
    };
    const end = () => {
      resizingChat = false;
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('lostpointercapture', end);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('lostpointercapture', end);
  }
  function resizeChatKey(event: KeyboardEvent) {
    const next = event.key === 'ArrowUp' ? documentShare - 0.04
      : event.key === 'ArrowDown' ? documentShare + 0.04
      : event.key === 'Home' ? 0.18 : event.key === 'End' ? 0.78
      : event.key === 'Enter' ? 0.6 : undefined;
    if (next === undefined) return;
    event.preventDefault();
    event.stopPropagation();
    documentShare = Math.max(0.18, Math.min(0.78, next));
  }

  // svelte-ignore state_referenced_locally
  let source = $state(spec.source);
  let host: HTMLDivElement | undefined = $state();
  let scroller: HTMLDivElement | undefined = $state();
  let editor = $state.raw<NarrativeEditor | null>(null);
  let missing = $state(false);
  let status = $state({ pending: false, error: "", version: 0, blocks: 0 });
  let cursor: CursorInfo = $state({ block: null, index: 0, heading: "", selection: "" });
  let narratives: { id: string; name: string; blocks: number }[] = $state([]);
  let outline: { id: string; text: string; level: number; view: boolean }[] = $state([]);
  let follow = $state(true);
  // ---- steps: words that change what a page shows (§10) -------------------
  let steps = $state({ at: -1, of: 0 });
  /** What the timeline shows and does is this text's, once it is looked at. */
  function tell() {
    if (!active()) return;
    if (!editor?.steps.length) return telling.leave(source);
    telling.show({ source, steps: editor.steps, changes: editor.changes, parts: editor.outline(), here: editor.here, far: editor.far,
      go: (n) => void step(n - steps.at, true), stand: (n, far) => void editor?.stand(n, far), until: (change, to) => void editor?.until(change, to), step, part });
  }
  /** The steps of the next paragraph one after another, or back to the end of the one before. */
  async function part(by: 1 | -1) {
    if (!editor) return;
    const all = editor.outline().filter((p) => p.level === 7), now = steps.at;
    if (by < 0) return void step((all.findLast((p) => p.end - 1 < now)?.end ?? 0) - 1 - now, false);
    const to = all.find((p) => p.end - 1 > now), run = ++playing;
    for (let n = now + 1; to && n < to.end && run === playing; n++) {
      await step(1, true, run);
      await new Promise((r) => setTimeout(r, editor!.far.in * 1000 + 250));
      // Another text has the page by now, or this one is closed.
      if (!editor?.reads) return;
    }
  }
  let playing = 0;
  async function step(by: number, play = by > 0, run = ++playing) {
    if (!editor || run !== playing) return;
    const to = steps.at + by;
    if (to >= steps.of) return;
    stepping = performance.now();
    if (play) await editor.go(to, "play");
    else await editor.stand(Math.max(-1, to));
    editor.parts()[Math.max(0, to)]?.[0]?.scrollIntoView({ block: "center", behavior: "smooth" });
  }
  /** While a step scrolls to its words, the scroll says nothing of its own. */
  let stepping = -1e9;

  // ---- the mention menu ----------------------------------------------
  let mention: MentionQuery | null = $state(null);
  let targets: { id: string; name: string; type: string | null; composition: string | null }[] = $state([]);
  let pick = $state(0);
  let mentionRequest = 0;
  $effect(() => {
    const q = mention;
    if (!q) {
      targets = [];
      return;
    }
    const n = ++mentionRequest;
    void doc.command({ op: "narrative_targets", query: q.query }).then((r) => {
      if (n === mentionRequest) {
        targets = r.ok ? r.targets : [];
        pick = 0;
      }
    });
  });
  function choose(i: number) {
    const t = targets[i];
    if (!t || !mention || !editor) return;
    editor.insertMention(mention, t.id, t.name, t.type);
    mention = null;
  }

  // ---- the editor's host ----------------------------------------------
  function makeEditor() {
    if (!host) return;
    playing++;
    if (editor) telling.leave(editor.source);
    editor?.destroy();
    host.replaceChildren();
    const e = new NarrativeEditor(host, {
      read: (s) => doc.command({ op: "narrative_read", source: s }),
      edit: (s, edits, steps, label) => doc.command({ op: "narrative_edit", source: s, edits: JSON.stringify(edits), steps: JSON.stringify(steps), label, actor: "human" }),
      watch: (expression, render) => doc.subscribe<{ text: string }>({ op: "narrative_value", expression }, r => render(r.text), undefined, panelOf?.()),
      undo: () => doc.undo(),
      redo: () => doc.redo(),
      probe: (node, action) => void doc.command({ op: "narrative_probe", node, action }),
      showView: (show, focus) => {
        showComposition(show);
        if (focus) void doc.command({ op: "focus", node: focus });
      },
      go: (source, step, how) => doc.command({ op: "narrative_go", source, step, how }),
      at: (source, step, far) => doc.command({ op: "narrative_at", source, step, far }),
      end: (source, change, step) => doc.command({ op: "narrative_end", source, change, step }),
      show: ({ page, focus }) => {
        if (page) showComposition(page);
        if (focus) void doc.command({ op: "focus", node: focus });
      },
      stop: (s) => void doc.command({ op: "narrative_stop", source: s }).catch(() => {}),
      viewName: (show) => titleOf(doc.composition(show)?.name ?? show),
      document: () => `${TAB} ${doc.generation} ${doc.documentEpoch}`,
    }, source);
    e.onStatus = (s) => {
      status = s;
      missing = !!s.error && /no narrative/.test(s.error);
      outline = readOutline(e);
    };
    e.onSteps = () => {
      steps = { at: e.here, of: e.steps.length };
      tell();
    };
    e.onCursor = (c) => (cursor = c);
    e.onMention = (q) => (mention = q);
    e.mentionKeys = (ev) => {
      if (!mention || !targets.length) return false;
      if (ev.key === "ArrowDown") pick = (pick + 1) % targets.length;
      else if (ev.key === "ArrowUp") pick = (pick + targets.length - 1) % targets.length;
      else if (ev.key === "Enter" || ev.key === "Tab") choose(pick);
      else if (ev.key === "Escape") mention = null;
      else return false;
      return true;
    };
    editor = e;
    registry.set(panel ?? source, api());
  }

  function readOutline(e: NarrativeEditor) {
    const out: { id: string; text: string; level: number; view: boolean }[] = [];
    e.view.state.doc.forEach((n) => {
      if (n.type.name === "heading" || n.type.name === "view") out.push({ id: n.attrs.id, text: n.type.name === "view" ? n.attrs.show : n.textContent, level: n.type.name === "heading" ? n.attrs.level : 3, view: n.type.name === "view" });
    });
    return out;
  }

  onMount(() => {
    makeEditor();
    void loadCompositions().catch(() => {});
  });
  onDestroy(() => {
    playing++;
    telling.leave(source);
    void editor?.flush();
    editor?.destroy();
    registry.delete(panel ?? source);
  });

  $effect(() => {
    if (active() && editor) untrack(tell);
  });
  $effect(() => {
    void doc.generation;
    const current = editor;
    if (!active() || !current) return;
    return doc.subscribe<NarrativeReadReply>({ op: "narrative_read", source }, r => void current.refresh(r), undefined, panelOf?.());
  });
  $effect(() => {
    void doc.generation;
    const current = editor;
    if (!current || !active() || mode === "exploration") return;
    current.watchValues(true);
    return () => current.watchValues(false);
  });

  $effect(() => {
    void doc.generation;
    if (!active()) return;
    return doc.subscribe<{ ok: boolean; narratives: typeof narratives }>({ op: "narrative_list" },
      r => narratives = r.ok ? r.narratives : []);
  });

  async function createNarrative() {
    const name = newName.trim() || "notes";
    const r = await doc.command({ op: "narrative_create", name, markdown: `# ${name[0].toUpperCase()}${name.slice(1)}\n\n`, actor: "human" });
    if (!r.ok) {
      status = { ...status, error: r.error ?? "could not create" };
      return;
    }
    source = name;
    missing = false;
    makeEditor();
  }
  let newName = $state("");

  function open(name: string) {
    if (name === source) return;
    void editor?.flush();
    source = name;
    makeEditor();
  }

  // ---- view blocks follow the reading position ------------------------
  $effect(() => {
    void status.version;
    void follow;
    if (!active() || !scroller || !editor || !follow || mode === "exploration") return;
    const root = scroller;
    const currentEditor = editor;
    const blocks = currentEditor.viewBlocks();
    // Reflow can move a block into the reading zone without a scroll. Keep
    // the baseline current on resize, and only open newly entered blocks in
    // response to a scroll of the narrative itself.
    const inZone = () => {
      const r = root.getBoundingClientRect();
      // Block views are vertically ordered in the editor. Seek to the
      // first intersection, then visit only the top quarter of the panel.
      const bottom = r.top + root.clientHeight / 4;
      let lo = 0, hi = blocks.length;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        if (blocks[mid].getBoundingClientRect().bottom < r.top) lo = mid + 1;
        else hi = mid;
      }
      const result = new Set<HTMLElement>();
      for (let i = lo; i < blocks.length && blocks[i].getBoundingClientRect().top <= bottom; i++) result.add(blocks[i]);
      return result;
    };
    // The last move above the line that is being read.
    const read = () => {
      const all = currentEditor.parts(), line = root.getBoundingClientRect().top + root.clientHeight * 0.42;
      const n = all.findIndex((parts) => parts && parts[0].getBoundingClientRect().bottom > line);
      return n < 0 ? all.length - 1 : n - 1;
    };
    let visible = inZone(), reached = read();
    let width = root.clientWidth, height = root.clientHeight;
    const resize = new ResizeObserver(() => {
      width = root.clientWidth;
      height = root.clientHeight;
      visible = inZone();
      reached = read();
    });
    resize.observe(root);
    const scroll = () => {
      const next = inZone(), at = read();
      if (at !== reached && performance.now() - stepping > 700) {
        if (at > reached) void currentEditor.go(at, "on");
        else void currentEditor.stand(at);
      }
      reached = at;
      if (root.clientWidth === width && root.clientHeight === height) {
        for (const el of next) {
          if (!visible.has(el) && el.dataset.show && currentEditor.shown !== el.dataset.show) currentEditor.showView(el.dataset.show, el.dataset.focus ?? "", el);
        }
      }
      width = root.clientWidth;
      height = root.clientHeight;
      visible = next;
    };
    root.addEventListener("scroll", scroll, { passive: true });
    return () => { root.removeEventListener("scroll", scroll); resize.disconnect(); };
  });

  // ---- the conversation ----------------------------------------------
  let writeAtCursor = $state(true);
  const cursorLabel = $derived(
    cursor.selection
      ? `Edits the selection${cursor.heading ? ` in “${cursor.heading}”` : ""}`
      : `Writes at the cursor${cursor.heading ? `, in “${cursor.heading}”` : ""}`,
  );
  $effect(() => {
    // Each mode's default target (§4.1): Authoring writes at the cursor,
    // Exploration talks only.
    writeAtCursor = mode !== "exploration";
  });
  const targetLabel = $derived(writeAtCursor ? cursorLabel : "Conversation only");

  /** Context appended to outgoing agent messages from this narrative panel. */
  function narrativeContext(): string {
    void editor?.flush();
    if (!writeAtCursor) return `(The author is talking in narrative "${source}", not writing: edit it only if asked.)`;
    const at = cursor.block ? ` after block [${cursor.block}]` : " at its end";
    const sel = cursor.selection ? `\nThe author has selected: "${cursor.selection.slice(0, 400)}".` : "";
    return `(The author's cursor is in the narrative "${source}"${at}${cursor.heading ? `, under the heading "${cursor.heading}"` : ""}.)${sel}`;
  }

  // ---- toolbar ---------------------------------------------------------
  // One row at any panel width: the block kinds, then bold and italic, then
  // the inserts, and a More menu at the end. What does not fit moves into
  // More, the least used first (`OVERFLOW`); More always holds Follow views
  // and the markdown import and export.
  type Kind = { id: string; label: string; icon: Component<any>; title?: string; run: () => void };
  const KINDS: Kind[] = [
    { id: "paragraph", label: "Paragraph", icon: Pilcrow, run: () => editor?.setKind("paragraph") },
    { id: "h1", label: "Heading 1", icon: Heading1, run: () => editor?.setKind("heading", { level: 1 }) },
    { id: "h2", label: "Heading 2", icon: Heading2, run: () => editor?.setKind("heading", { level: 2 }) },
    { id: "bullet", label: "Bulleted item", icon: List, run: () => editor?.setKind("bullet") },
    { id: "ordered", label: "Numbered item", icon: ListOrdered, run: () => editor?.setKind("ordered") },
    { id: "quote", label: "Quote", icon: TextQuote, run: () => editor?.setKind("quote") },
    { id: "code", label: "Code", icon: Code, run: () => editor?.setKind("code") },
  ];
  const MARKS: Kind[] = [
    { id: "bold", label: "Bold", title: "Bold (⌘B)", icon: Bold, run: () => editor?.toggle("strong") },
    { id: "italic", label: "Italic", title: "Italic (⌘I)", icon: Italic, run: () => editor?.toggle("em") },
  ];
  const OVERFLOW = ["code", "quote", "value", "view", "ordered", "bullet", "h2"];
  const BUTTON = 26; // a 24 px icon button and the 2 px gap after it
  const SEP = 9;
  let toolsWidth = $state(0);
  const overflow = $derived.by(() => {
    const out = new Set<string>();
    if (!toolsWidth) return out;
    const room = toolsWidth - 12 - BUTTON; // the row's padding, and More
    const width = () => {
      const blocks = KINDS.filter((k) => !out.has(k.id)).length;
      const inserts = ["view", "value"].filter((k) => !out.has(k)).length;
      return (blocks + MARKS.length + inserts) * BUTTON + SEP * (inserts ? 2 : 1);
    };
    for (const id of OVERFLOW) {
      if (width() <= room) break;
      out.add(id);
    }
    return out;
  });
  let compositions: { id: string; name: string | null; dims: string }[] = $state([]);
  async function loadCompositions() {
    compositions = await doc.command({ op: "compositions" });
  }
  let valueLeaf = $state("");
  let valueDigits = $state("");
  let valueError = $state("");
  let showValue = $state(false);
  async function insertValue() {
    valueError = "";
    let leaf = valueLeaf.trim();
    // `name.facet.field` names the node by name.
    const m = /^([^#.][^.]*)\.([a-z0-9_]+\.[a-z0-9_]+)$/i.exec(leaf);
    if (m) {
      const r = await doc.command({ op: "narrative_targets", query: m[1] });
      const found = r.ok ? r.targets : [];
      const hit = found.find((t) => t.name === m[1]) ?? found[0];
      if (!hit) {
        valueError = `nothing is named ${m[1]}`;
        return;
      }
      leaf = `${hit.id}.${m[2]}`;
    }
    if (!/^#[0-9A-Za-z_/]+\.[a-z0-9_]+\.[a-z0-9_]+$/i.test(leaf)) {
      valueError = "a leaf: #4.size.w or square.transform2d.x";
      return;
    }
    editor?.insertValue(leaf, null, valueDigits === "" ? null : Number(valueDigits));
    showValue = false;
    valueLeaf = "";
  }

  async function exportMarkdown() {
    await editor?.flush();
    const r = await doc.command({ op: "narrative_markdown", source, ids: false });
    if (!r.ok) return;
    const url = URL.createObjectURL(new Blob([r.markdown], { type: "text/markdown" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = `${(r.name || "narrative").replace(/[^\w.-]+/g, "-")}.md`;
    a.click();
    URL.revokeObjectURL(url);
  }
  let mdInput: HTMLInputElement | undefined = $state();
  async function importMarkdown(ev: Event) {
    const input = ev.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    const name = file.name.replace(/\.(md|markdown|txt)$/i, "");
    const r = await doc.command({ op: "narrative_create", name, markdown: await file.text(), actor: "human" });
    if (r.ok) {
      left = { source: name, problems: r.problems };
      open(name);
    }
  }
  /** What the last import could not take along. */
  let left = $state<{ source: string; problems: string[] }>({ source: "", problems: [] });

  // ---- for the driver ---------------------------------------------------
  function api() {
    return {
      source: () => source,
      editor: () => editor,
      mode: (m?: Mode) => (m ? (mode = m) : mode),
      flush: () => editor?.flush(),
      step,
      steps: () => ({ ...steps }),
      status: () => ({ ...status, missing, cursor: { ...cursor }, target: targetLabel, shown: editor?.shown ?? "" }),
    };
  }
</script>

{#snippet viewChoices()}
  <div class="ui-menu-heading">Show a composition</div>
  {#each compositions as c (c.id)}
    <DropdownMenu.Item class="ui-menu-item" onSelect={() => editor?.insertViewBlock(c.name ?? c.id, "")}>
      <span>{c.name ?? c.id}</span><span class="ui-hint">{c.dims}</span>
    </DropdownMenu.Item>
  {/each}
{/snippet}

<script module lang="ts">
  /** Open narrative panels, by view id, for the driver (`__narrative`). */
  const registry = new Map<string, unknown>();
  /** This page of the browser: what is copied elsewhere is words. */
  const TAB = Math.random().toString(36).slice(2);
  if (typeof window !== "undefined") (window as any).__narrative = registry;
</script>

<section class="html-view narrative" data-mode={mode}>
  <header class="ui-panel-header bar">
    <Select
        variant="quiet"
        class="pick"
        label="Narrative"
        value={source}
        items={[
          ...(narratives.some((n) => n.name === source || n.id === source) ? [] : [{ value: source, label: source }]),
          ...narratives.map((n) => ({ value: n.name || n.id, label: n.name || n.id })),
        ]}
        onChange={(v) => open(v)}
      />
    <span class="state" title={status.error || `v${status.version}`}>
      {#if status.error && !missing}<span class="err"><TriangleAlert size={12} strokeWidth={1.75} /> {status.error}</span>{:else if left.source === source && left.problems.length}<span class="err" title={left.problems.join("\n")}><TriangleAlert size={12} strokeWidth={1.75} /> {left.problems.length} left out</span>{:else if status.pending}saving…{:else}saved{/if}
    </span>
    <span class="ui-spacer"></span>
    {#if steps.of}
      <span class="steps">
        <IconButton icon={StepBack} label="One step back" disabled={steps.at < 0} onclick={() => step(-1)} />
        <span class="count">{steps.at + 1} / {steps.of}</span>
        <IconButton icon={StepForward} label="One step on" disabled={steps.at + 1 >= steps.of} onclick={() => step(1)} />
      </span>
    {/if}
    <!-- The shared segmented look (Segmented.svelte) with each mode's
         `data-mode-button`, which the driver's scripts click. -->
    <ToggleGroup.Root type="single" class="ui-segmented is-inline modes" aria-label="Layout" value={mode} onValueChange={(v) => v && (mode = v as Mode)}>
      {#each MODES as { value: m, label, icon: ModeIcon } (m)}
        <ToggleGroup.Item value={m} class="ui-segment" data-mode-button={m} aria-label={label} title={label}><ModeIcon size={14} strokeWidth={1.75} /></ToggleGroup.Item>
      {/each}
    </ToggleGroup.Root>
  </header>

  {#if missing}
    <EmptyState icon={BookOpen} title="No narrative named “{source}”" class="missing-narrative">
      Make one, import markdown{narratives.length ? ", or open another" : ""}.
      {#snippet actions()}
        <TextInput placeholder="name" aria-label="New narrative's name" bind:value={newName} onkeydown={(e: KeyboardEvent) => e.key === "Enter" && createNarrative()} />
        <Button variant="primary" onclick={createNarrative}>New narrative</Button>
        <Button variant="outline" onclick={() => mdInput?.click()}><Upload size={14} strokeWidth={1.75} />Import .md…</Button>
        {#each narratives as n (n.id)}<Button small onclick={() => open(n.name || n.id)}>{n.name || n.id}</Button>{/each}
      {/snippet}
    </EmptyState>
  {/if}

  <div class="body" class:hidden={missing} bind:this={body} style:--document-share={documentShare} style:--chat-share={1 - documentShare}>
    <div class="doc" class:collapsed={mode === "exploration"}>
      {#if mode !== "exploration"}
        <div class="tools" role="toolbar" aria-label="Formatting" bind:clientWidth={toolsWidth}>
          {#each KINDS as k (k.id)}
            {#if !overflow.has(k.id)}<IconButton icon={k.icon} label={k.label} onclick={k.run} />{/if}
          {/each}
          <span class="sep"></span>
          {#each MARKS as k (k.id)}<IconButton icon={k.icon} label={k.label} title={k.title} onclick={k.run} />{/each}
          {#if !overflow.has("view") || !overflow.has("value")}<span class="sep"></span>{/if}
          {#if !overflow.has("view")}
            <DropdownMenu.Root onOpenChange={(o) => o && loadCompositions()}>
              <DropdownMenu.Trigger class="ui-icon-button" aria-label="Insert a view block" title="Insert a view block">
                <SquareCode size={14} strokeWidth={1.75} />
              </DropdownMenu.Trigger>
              <DropdownMenu.Portal>
                <DropdownMenu.Content class="ui-menu" sideOffset={4} align="start">
                  {@render viewChoices()}
                </DropdownMenu.Content>
              </DropdownMenu.Portal>
            </DropdownMenu.Root>
          {/if}
          {#if !overflow.has("value")}
            <IconButton icon={Variable} label="Insert a live value" pressed={showValue} onPressedChange={(v: boolean) => (showValue = v)} />
          {/if}
          <span class="ui-spacer"></span>
          <DropdownMenu.Root onOpenChange={(o) => o && overflow.has("view") && loadCompositions()}>
            <DropdownMenu.Trigger class="ui-icon-button" aria-label="More" title="More">
              <Ellipsis size={14} strokeWidth={1.75} />
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content class="ui-menu" sideOffset={4} align="end">
                {#each KINDS.filter((k) => overflow.has(k.id)) as k (k.id)}
                  <DropdownMenu.Item class="ui-menu-item" onSelect={k.run}><k.icon size={14} strokeWidth={1.75} /><span>{k.label}</span></DropdownMenu.Item>
                {/each}
                {#if overflow.has("view")}
                  <DropdownMenu.Sub>
                    <DropdownMenu.SubTrigger class="ui-menu-item"><SquareCode size={14} strokeWidth={1.75} /><span>Insert a view block</span><ChevronRight class="ui-submenu-chevron" size={14} strokeWidth={1.75} /></DropdownMenu.SubTrigger>
                    <DropdownMenu.SubContent class="ui-menu" sideOffset={4}>{@render viewChoices()}</DropdownMenu.SubContent>
                  </DropdownMenu.Sub>
                {/if}
                {#if overflow.has("value")}
                  <DropdownMenu.Item class="ui-menu-item" onSelect={() => (showValue = !showValue)}><Variable size={14} strokeWidth={1.75} /><span>Insert a live value</span></DropdownMenu.Item>
                {/if}
                {#if overflow.size}<DropdownMenu.Separator class="ui-menu-separator" />{/if}
                <DropdownMenu.CheckboxItem class="ui-menu-item" bind:checked={follow} closeOnSelect={false} title="Show each view block's composition as it scrolls to the top">
                  {#snippet children({ checked })}
                    <span class="ui-menu-check">{#if checked}<Check size={14} strokeWidth={1.75} />{/if}</span><span>Follow views</span><span class="ui-hint">as you scroll</span>
                  {/snippet}
                </DropdownMenu.CheckboxItem>
                <DropdownMenu.Separator class="ui-menu-separator" />
                <DropdownMenu.Item class="ui-menu-item" onSelect={exportMarkdown}><Download size={14} strokeWidth={1.75} /><span>Export as markdown</span></DropdownMenu.Item>
                <DropdownMenu.Item class="ui-menu-item" onSelect={() => mdInput?.click()}><Upload size={14} strokeWidth={1.75} /><span>Import markdown as a new narrative…</span></DropdownMenu.Item>
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        </div>
        {#if showValue}
          <div class="value-form">
            <TextInput class="leaf" aria-label="Leaf" placeholder="#4.size.w or square.transform2d.x" bind:value={valueLeaf} onkeydown={(e: KeyboardEvent) => e.key === "Enter" && insertValue()} />
            <TextInput class="digits" aria-label="Digits" placeholder="digits" bind:value={valueDigits} />
            <Button variant="outline" small onclick={insertValue}>Insert</Button>
            {#if valueError}<span class="err">{valueError}</span>{/if}
          </div>
        {/if}
      {:else}
        <nav class="outline" aria-label="Outline">
          {#each outline as o (o.id)}
            <BitsButton.Root class="outline-item" style="padding-left: {(o.level - 1) * 10 + 6}px" onclick={() => {
              mode = "hybrid";
              setTimeout(() => editor?.reveal(o.id), 0);
            }}>{#if o.view}<SquarePlay size={14} strokeWidth={1.75} />{/if}<span>{o.text || "(untitled)"}</span></BitsButton.Root>
          {/each}
        </nav>
      {/if}
      <div class="scroll" bind:this={scroller} class:hidden={mode === "exploration"}>
        <div class="editor" bind:this={host}></div>
      </div>
    </div>

    {#if mode === 'hybrid'}
      <!-- Focusable separators implement the WAI-ARIA window splitter pattern. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex a11y_no_noninteractive_element_interactions -->
      <div class="chat-divider" class:dragging={resizingChat} role="separator" tabindex="0"
        aria-label="Resize document and chat history" aria-orientation="horizontal"
        aria-valuemin={18} aria-valuemax={78} aria-valuenow={Math.round(documentShare * 100)}
        aria-valuetext={`Document ${Math.round(documentShare * 100)}%, chat ${Math.round((1 - documentShare) * 100)}%`}
        title="Drag to resize chat · Arrow keys to adjust · Enter to reset"
        onpointerdown={resizeChat} onkeydown={resizeChatKey} ondblclick={() => documentShare = 0.6}>
        <span></span>
      </div>
    {/if}
    <div class="conversation-host" class:compact={mode === 'authoring'}>
      <AgentPanel compact={mode === 'authoring'} contextPrefix={narrativeContext} />
    </div>
  </div>
  <input type="file" accept=".md,.markdown,.txt,text/markdown" bind:this={mdInput} hidden onchange={importMarkdown} />

  {#if mention && targets.length}
    <div class="mentions ui-menu" role="listbox" style:left="{mention.left}px" style:top="{mention.bottom + 4}px">
      {#each targets as t, i (t.id)}
        <BitsButton.Root class="ui-menu-item mention" role="option" aria-selected={i === pick} data-highlighted={i === pick ? "" : undefined} onmousedown={(e: MouseEvent) => {
          e.preventDefault();
          choose(i);
        }}>
          <span>{t.name}</span><span class="ui-hint">{t.type}{t.composition ? ` · ${t.composition}` : ""} {t.id}</span>
        </BitsButton.Root>
      {/each}
    </div>
  {/if}
</section>

<style>
  /* How far the line under a move's words is filled. */
  @property --far {
    syntax: "<number>";
    inherits: false;
    initial-value: 0;
  }
  .narrative {
    padding: 0 !important;
    gap: 0 !important;
  }
  .bar :global(.pick) {
    flex: 0 1 auto;
    min-width: 0;
    font-weight: 600;
  }
  /* In a narrow panel the save state gives way before the narrative's name. */
  .state {
    flex: 0 100 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-faint);
    font-size: var(--text-sm);
  }
  .bar :global(.modes) {
    flex: none;
  }
  .steps {
    display: inline-flex;
    align-items: center;
    flex: none;
    gap: 2px;
  }
  .count {
    min-width: 4.5ch;
    text-align: center;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .err {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--danger);
  }
  .narrative :global(.missing-narrative .ui-empty-actions) {
    flex-wrap: wrap;
    justify-content: center;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .hidden {
    display: none !important;
  }
  .doc {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .narrative[data-mode="hybrid"] .doc {
    flex: var(--document-share) 1 0;
    min-height: min(100px, 25%);
  }
  .doc.collapsed {
    flex: none;
    max-height: 35%;
    overflow: auto;
    border-bottom: 1px solid var(--border);
  }
  /* The formatting toolbar: one row in the panel header's rhythm; what
     does not fit is in its More menu. */
  .tools {
    display: flex;
    align-items: center;
    flex: none;
    gap: 2px;
    height: var(--panel-header-h);
    padding: 0 6px;
    border-bottom: 1px solid var(--border);
    overflow: hidden;
  }
  .tools .sep {
    flex: none;
    width: 1px;
    height: 16px;
    background: var(--border);
    margin: 0 3px;
  }
  .tools .ui-spacer {
    flex: 1;
  }
  .value-form {
    display: flex;
    gap: 6px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    align-items: center;
  }
  .value-form :global(.leaf) {
    flex: 1;
  }
  .value-form :global(.digits) {
    flex: none;
    width: 70px;
  }
  .outline {
    display: flex;
    flex-direction: column;
    padding: 6px;
  }
  .outline :global(.outline-item) {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: var(--control-h-sm);
    text-align: left;
    border: none;
    background: none;
    padding: 0 6px;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-md);
    cursor: pointer;
    border-radius: var(--radius);
  }
  .outline :global(.outline-item > svg) {
    flex: none;
    color: var(--fg-faint);
  }
  .outline :global(.outline-item:hover) {
    background: var(--hover);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .narrative .editor :global(.ProseMirror) {
    outline: none;
    padding: 12px 18px 40vh;
    font-size: var(--text-lg);
    line-height: 1.55;
    white-space: pre-wrap;
    word-wrap: break-word;
  }
  .narrative .editor :global(.ProseMirror p) {
    margin: 0 0 0.6em;
  }
  .narrative .editor :global(.ProseMirror h1) {
    font-size: 1.5em;
    margin: 0.3em 0 0.5em;
  }
  .narrative .editor :global(.ProseMirror h2) {
    font-size: 1.2em;
    margin: 0.8em 0 0.4em;
  }
  .narrative .editor :global(.ProseMirror h3) {
    font-size: 1.05em;
  }
  .narrative .editor :global(.nb-bullet),
  .narrative .editor :global(.nb-ordered) {
    position: relative;
    padding-left: 1.4em;
    margin: 0 0 0.25em !important;
  }
  .narrative .editor :global(.nb-bullet)::before {
    content: "•";
    position: absolute;
    left: 0.4em;
  }
  .narrative .editor :global(.nb-ordered)::before {
    content: "–";
    position: absolute;
    left: 0.3em;
    color: var(--fg-faint);
  }
  .narrative .editor :global(blockquote) {
    margin: 0 0 0.6em;
    padding-left: 10px;
    border-left: 3px solid var(--border-strong);
    color: var(--fg-muted);
  }
  .narrative .editor :global(pre) {
    background: var(--bg-sunken);
    padding: 8px;
    border-radius: var(--radius);
    font-size: var(--text-md);
  }
  .narrative .editor :global(.nb-mention) {
    color: var(--accent);
    border-bottom: 1px dotted var(--accent);
    cursor: pointer;
  }
  .narrative .editor :global(.nb-mention.nb-chip) {
    background: var(--accent-soft);
    border-bottom: none;
    border-radius: var(--radius-sm);
    padding: 0 3px;
  }
  .narrative .editor :global(.nb-mention:hover) {
    background: var(--accent-soft);
  }
  /* Steps with others in them: their own words take no turn. */
  .narrative .editor :global(.nb-outer) {
    border-bottom: 1px dotted var(--border-strong);
    padding-bottom: 5px;
  }
  /* Words that change the picture: a line under them, and a ground when it is their turn. */
  .narrative .editor :global(.nb-go) {
    cursor: pointer;
  }
  .narrative .editor :global(.nb-far) {
    padding-bottom: 2px;
    background: linear-gradient(var(--accent), var(--accent)) 0 100% / calc(var(--far) * 100%) 1.5px no-repeat,
      linear-gradient(var(--border-strong), var(--border-strong)) 0 100% / 100% 1.5px no-repeat;
    transition: --far var(--far-in) linear var(--far-after);
  }
  /* A step without words. */
  .narrative .editor :global(.nb-quiet) {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin: 0 3px;
    padding: 0;
    vertical-align: middle;
    border-radius: 50%;
    background: var(--border-strong);
    cursor: pointer;
  }
  /* The editor puts a break behind one that ends a paragraph: that would be an empty line. */
  .narrative .editor :global(:has(.nb-quiet) > .ProseMirror-trailingBreak) {
    display: none;
  }
  /* One that turns to another page: a ring. */
  .narrative .editor :global(.nb-turn) {
    background: none;
    border: 1.5px solid var(--border-strong);
  }
  .narrative .editor :global(.nb-quiet.nb-here),
  .narrative .editor :global(.nb-quiet.nb-past) {
    background: var(--accent);
  }
  .narrative .editor :global(.nb-scrubbing),
  .narrative .editor :global(.nb-scrubbing .nb-go) {
    cursor: ew-resize;
  }
  .narrative .editor :global(.nb-far:hover),
  .narrative .editor :global(.nb-far.nb-here) {
    background-color: var(--accent-soft);
  }
  .narrative .editor :global(.nb-past) {
    color: var(--fg-muted);
  }
  .narrative .editor :global(.nb-stale) {
    color: var(--fg-faint);
    text-decoration: line-through;
    border-bottom-color: var(--fg-faint);
  }
  .narrative .editor :global(.nb-value) {
    font-variant-numeric: tabular-nums;
    background: var(--bg-sunken);
    border-radius: var(--radius-sm);
    padding: 0 4px;
    font-family: var(--font-mono);
    font-size: 0.92em;
  }
  .narrative .editor :global(.nb-view) {
    margin: 0.8em 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    overflow: hidden;
  }
  .narrative .editor :global(.nb-view.nb-view-shown) {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent-soft);
  }
  /* A view block's header: the disclosure look (`.ui-disclosure-trigger`,
     its chevron from editor.ts) across the block's top. */
  .narrative .editor :global(.nb-view-header) {
    display: flex;
    width: 100%;
    min-height: var(--control-h);
    margin: 0;
    padding: 0 10px 0 6px;
    border-radius: 0;
    background: var(--bg-sunken);
    text-align: left;
  }
  .narrative .editor :global(.nb-view-header:hover) {
    background: var(--hover);
  }
  .narrative .editor :global(.nb-view-caption) {
    padding: 6px 10px;
    min-height: 1.4em;
    color: var(--fg-muted);
    font-style: italic;
  }
  .narrative .editor :global(.nb-changed) {
    background: color-mix(in srgb, var(--accent-soft) 60%, transparent);
    box-shadow: -3px 0 0 var(--accent);
  }
  .conversation-host {
    flex: var(--chat-share) 1 0;
    min-height: 0;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
  }
  .conversation-host.compact {
    flex: none;
    max-height: 320px;
    border-top: none;
  }
  .narrative[data-mode="hybrid"] .conversation-host { border-top: none; min-height: min(220px, 50%); }
  .chat-divider {
    flex: none; height: 12px; display: flex; align-items: center; justify-content: center;
    cursor: row-resize; touch-action: none; outline: none;
  }
  .chat-divider span { width: 40px; height: 3px; border-radius: 2px; background: var(--border-strong); }
  .chat-divider:hover span, .chat-divider.dragging span, .chat-divider:focus-visible span { background: var(--accent); }
  .chat-divider:focus-visible { box-shadow: inset 0 0 0 2px var(--accent); }
  .narrative[data-mode="exploration"] .conversation-host {
    flex: 1;
  }
  /* The # menu: the shared menu surface (`.ui-menu`), at the caret. */
  .mentions {
    position: fixed;
    min-width: 220px;
    max-height: 240px;
    display: flex;
    flex-direction: column;
    pointer-events: auto;
  }
  .mentions :global(.mention) {
    width: 100%;
    border: none;
    background: none;
    color: inherit;
    text-align: left;
    font: inherit;
  }
</style>
