<script lang="ts">
  // Non-destructive crop inspector for a selected 3D image mesh: reads the
  // image plane's preview PNG and normalized top-left crop bounds (0..1),
  // shows a visual preview with draggable/keyboard-accessible crop boundaries
  // and percentage fields, and commits Apply / Reset edits through the
  // runtime helper. Refreshes when document edits or undo/redo change the
  // authored version.
  import { onDestroy } from "svelte";
  import Check from "@lucide/svelte/icons/check";
  import Crop from "@lucide/svelte/icons/crop";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import X from "@lucide/svelte/icons/x";
  import { controllerManager } from "../../controller-manager.svelte";
  import { cropImagePlane, readImagePlane } from "../../runtime/image_plane";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Section from "../../lib/ui/Section.svelte";

  type CropBounds = { left: number; top: number; right: number; bottom: number };
  type ImagePlaneInfo = { png: string } & CropBounds;
  type Edge = "left" | "top" | "right" | "bottom";
  type DragMode = Edge | "top-left" | "top-right" | "bottom-left" | "bottom-right" | "move";

  const FULL_CROP: CropBounds = { left: 0, top: 0, right: 1, bottom: 1 };
  const MIN_SIZE = 0.01;
  const EPS = 1e-4;

  let { node }: { node: string } = $props();

  const doc = controllerManager.docClient;

  let plane = $state<ImagePlaneInfo | null>(null);
  let committed = $state<CropBounds>({ ...FULL_CROP });
  let draft = $state<CropBounds>({ ...FULL_CROP });
  let loading = $state(false);
  let applying = $state(false);
  let readError = $state("");
  let cropError = $state("");
  let previewError = $state(false);
  let naturalSize = $state<{ w: number; h: number } | null>(null);
  let dragging = $state<DragMode | null>(null);
  let frameEl = $state<HTMLDivElement | undefined>(undefined);
  let focusedEdge = $state<Edge | null>(null);
  let fieldText = $state<Record<Edge, string>>({ left: "0", top: "0", right: "100", bottom: "100" });

  let loadSeq = 0;
  let loadedNode = "";
  let destroyed = false;
  let cleanupDrag: (() => void) | null = null;

  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
  const round4 = (v: number) => Math.round(v * 10000) / 10000;
  const formatPct = (v: number) => String(Math.round(v * 1000) / 10);
  const pct = (v: number) => Math.round(v * 100);

  function sanitizeBounds(b: CropBounds): CropBounds {
    let left = clamp(Number.isFinite(b.left) ? b.left : 0, 0, 1 - MIN_SIZE);
    let top = clamp(Number.isFinite(b.top) ? b.top : 0, 0, 1 - MIN_SIZE);
    let right = clamp(Number.isFinite(b.right) ? b.right : 1, left + MIN_SIZE, 1);
    let bottom = clamp(Number.isFinite(b.bottom) ? b.bottom : 1, top + MIN_SIZE, 1);
    left = round4(left);
    top = round4(top);
    right = round4(right);
    bottom = round4(bottom);
    return { left, top, right, bottom };
  }

  function sameCrop(a: CropBounds, b: CropBounds): boolean {
    return (
      Math.abs(a.left - b.left) < EPS &&
      Math.abs(a.top - b.top) < EPS &&
      Math.abs(a.right - b.right) < EPS &&
      Math.abs(a.bottom - b.bottom) < EPS
    );
  }

  function errorMessage(e: unknown, fallback: string): string {
    const msg = e instanceof Error ? e.message : String(e);
    return msg.trim() || fallback;
  }

  function syncFieldTexts(b: CropBounds, skip: Edge | null = focusedEdge) {
    for (const edge of ["left", "top", "right", "bottom"] as const) {
      if (edge !== skip) fieldText[edge] = formatPct(b[edge]);
    }
  }

  function setDraft(next: CropBounds, skipEdge: Edge | null = focusedEdge) {
    draft = sanitizeBounds(next);
    cropError = "";
    syncFieldTexts(draft, skipEdge);
  }

  async function load(id: string, forceSyncDraft = false) {
    const seq = ++loadSeq;
    const switchedNode = id !== loadedNode;
    if (switchedNode) {
      loadedNode = id;
      plane = null;
      committed = { ...FULL_CROP };
      draft = { ...FULL_CROP };
      syncFieldTexts(draft, null);
      naturalSize = null;
      previewError = false;
      cropError = "";
    }
    readError = "";
    loading = true;
    try {
      const result = await readImagePlane(id);
      if (destroyed || seq !== loadSeq || id !== node) return;
      if (!result) {
        plane = null;
        committed = { ...FULL_CROP };
        draft = { ...FULL_CROP };
        syncFieldTexts(draft, null);
        return;
      }
      const nextCommitted = sanitizeBounds(result);
      const prevCommitted = committed;
      const hadPlane = plane !== null;
      const pngChanged = !plane || plane.png !== result.png;
      if (pngChanged) {
        previewError = false;
        naturalSize = null;
      }
      plane = { png: result.png, ...nextCommitted };
      committed = nextCommitted;
      // Refresh draft on first load, node switch, explicit post-apply reload,
      // or whenever committed bounds changed externally (e.g. undo/redo/edit).
      if (switchedNode || !hadPlane || forceSyncDraft || !sameCrop(prevCommitted, nextCommitted)) {
        draft = { ...nextCommitted };
        syncFieldTexts(draft, null);
      }
    } catch (e) {
      if (destroyed || seq !== loadSeq || id !== node) return;
      readError = errorMessage(e, "Could not read image plane.");
    } finally {
      if (!destroyed && seq === loadSeq) loading = false;
    }
  }

  // Re-read when selecting a mesh, after edits/undo/redo (`doc.version`),
  // document reset (`doc.documentEpoch`), or engine restart (`doc.generation`).
  $effect(() => {
    const id = node;
    void doc.generation;
    void doc.documentEpoch;
    void doc.version;
    if (!id) {
      loadSeq++;
      loadedNode = "";
      plane = null;
      readError = "";
      cropError = "";
      return;
    }
    void load(id);
  });

  onDestroy(() => {
    destroyed = true;
    loadSeq++;
    cleanupDrag?.();
    cleanupDrag = null;
  });

  const imageSrc = $derived(
    plane?.png
      ? plane.png.startsWith("data:")
        ? plane.png
        : `data:image/png;base64,${plane.png}`
      : "",
  );
  const aspect = $derived(naturalSize && naturalSize.h > 0 ? naturalSize.w / naturalSize.h : 1);
  const isPixelArt = $derived(!!naturalSize && naturalSize.w <= 64 && naturalSize.h <= 64);
  const isDirty = $derived(!!plane && !sameCrop(draft, committed));
  const isCommittedFull = $derived(sameCrop(committed, FULL_CROP));
  const isDraftFull = $derived(sameCrop(draft, FULL_CROP));
  const canReset = $derived(!!plane && (!isCommittedFull || !isDraftFull));
  const summary = $derived(`${Math.round((draft.right - draft.left) * 100)}% × ${Math.round((draft.bottom - draft.top) * 100)}%`);

  function onImageLoad(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    if (img.naturalWidth > 0 && img.naturalHeight > 0) {
      naturalSize = { w: img.naturalWidth, h: img.naturalHeight };
      previewError = false;
    }
  }

  function startDrag(mode: DragMode, e: PointerEvent) {
    if (applying || !frameEl || e.button !== 0) return;
    if (mode === "move" && isDraftFull) return;
    e.preventDefault();
    e.stopPropagation();

    const target = e.currentTarget as HTMLElement | null;
    const pointerId = e.pointerId;
    try {
      target?.setPointerCapture(pointerId);
    } catch {
      // Synthetic pointer events may not have an active pointer to capture.
    }

    const rect = frameEl.getBoundingClientRect();
    const width = Math.max(rect.width, 1);
    const height = Math.max(rect.height, 1);
    const startX = e.clientX;
    const startY = e.clientY;
    const start: CropBounds = { ...draft };

    cleanupDrag?.();
    dragging = mode;
    cropError = "";

    const move = (m: PointerEvent) => {
      const dx = (m.clientX - startX) / width;
      const dy = (m.clientY - startY) / height;
      if (mode === "move") {
        const w = start.right - start.left;
        const h = start.bottom - start.top;
        const left = clamp(start.left + dx, 0, 1 - w);
        const top = clamp(start.top + dy, 0, 1 - h);
        setDraft({ left, top, right: left + w, bottom: top + h }, null);
        return;
      }
      let { left, top, right, bottom } = start;
      if (mode === "left" || mode === "top-left" || mode === "bottom-left") {
        left = clamp(start.left + dx, 0, start.right - MIN_SIZE);
      }
      if (mode === "right" || mode === "top-right" || mode === "bottom-right") {
        right = clamp(start.right + dx, start.left + MIN_SIZE, 1);
      }
      if (mode === "top" || mode === "top-left" || mode === "top-right") {
        top = clamp(start.top + dy, 0, start.bottom - MIN_SIZE);
      }
      if (mode === "bottom" || mode === "bottom-left" || mode === "bottom-right") {
        bottom = clamp(start.bottom + dy, start.top + MIN_SIZE, 1);
      }
      setDraft({ left, top, right, bottom }, null);
    };

    const finish = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", finish);
      window.removeEventListener("pointercancel", finish);
      try {
        if (target?.hasPointerCapture(pointerId)) target.releasePointerCapture(pointerId);
      } catch {
        // Ignore release errors on detached/synthetic pointers.
      }
      dragging = null;
      cleanupDrag = null;
    };

    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", finish);
    window.addEventListener("pointercancel", finish);
    cleanupDrag = finish;
  }

  function onHandleKey(mode: DragMode, e: KeyboardEvent) {
    if (applying) return;
    const step = e.shiftKey ? 0.05 : 0.01;
    let dx = 0;
    let dy = 0;

    if (e.key === "Enter") {
      if (isDirty) {
        e.preventDefault();
        e.stopPropagation();
        void applyCrop();
      }
      return;
    }
    if (e.key === "Escape") {
      if (isDirty) {
        e.preventDefault();
        e.stopPropagation();
        setDraft({ ...committed }, null);
      }
      return;
    }

    if (e.key === "ArrowLeft") dx = -step;
    else if (e.key === "ArrowRight") dx = step;
    else if (e.key === "ArrowUp") dy = -step;
    else if (e.key === "ArrowDown") dy = step;
    else if (e.key === "Home" || e.key === "End") {
      const toEnd = e.key === "End";
      const next = { ...draft };
      if (mode === "left") next.left = toEnd ? next.right - MIN_SIZE : 0;
      else if (mode === "right") next.right = toEnd ? 1 : next.left + MIN_SIZE;
      else if (mode === "top") next.top = toEnd ? next.bottom - MIN_SIZE : 0;
      else if (mode === "bottom") next.bottom = toEnd ? 1 : next.top + MIN_SIZE;
      else return;
      e.preventDefault();
      e.stopPropagation();
      setDraft(next, null);
      return;
    } else {
      return;
    }

    const usesX = mode !== "top" && mode !== "bottom";
    const usesY = mode !== "left" && mode !== "right";
    if ((dx !== 0 && !usesX) || (dy !== 0 && !usesY)) return;

    e.preventDefault();
    e.stopPropagation();

    if (mode === "move") {
      const w = draft.right - draft.left;
      const h = draft.bottom - draft.top;
      const left = clamp(draft.left + dx, 0, 1 - w);
      const top = clamp(draft.top + dy, 0, 1 - h);
      setDraft({ left, top, right: left + w, bottom: top + h }, null);
      return;
    }

    const next = { ...draft };
    if (mode === "left" || mode === "top-left" || mode === "bottom-left") {
      next.left = clamp(draft.left + dx, 0, draft.right - MIN_SIZE);
    }
    if (mode === "right" || mode === "top-right" || mode === "bottom-right") {
      next.right = clamp(draft.right + dx, draft.left + MIN_SIZE, 1);
    }
    if (mode === "top" || mode === "top-left" || mode === "top-right") {
      next.top = clamp(draft.top + dy, 0, draft.bottom - MIN_SIZE);
    }
    if (mode === "bottom" || mode === "bottom-left" || mode === "bottom-right") {
      next.bottom = clamp(draft.bottom + dy, draft.top + MIN_SIZE, 1);
    }
    setDraft(next, null);
  }

  function applyEdgePercent(edge: Edge, raw: string, normalizeText: boolean) {
    const cleaned = raw.replace(/%$/, "").trim();
    const parsed = Number.parseFloat(cleaned);
    if (!Number.isFinite(parsed)) {
      if (normalizeText) fieldText[edge] = formatPct(draft[edge]);
      return;
    }
    const v = parsed / 100;
    const next = { ...draft };
    if (edge === "left") next.left = clamp(v, 0, draft.right - MIN_SIZE);
    else if (edge === "right") next.right = clamp(v, draft.left + MIN_SIZE, 1);
    else if (edge === "top") next.top = clamp(v, 0, draft.bottom - MIN_SIZE);
    else if (edge === "bottom") next.bottom = clamp(v, draft.top + MIN_SIZE, 1);
    setDraft(next, normalizeText ? null : edge);
  }

  async function applyCrop() {
    if (!plane || applying || !isDirty) return;
    const targetNode = node;
    const nextCrop = sanitizeBounds(draft);
    applying = true;
    cropError = "";
    try {
      await cropImagePlane(targetNode, nextCrop);
      if (destroyed || targetNode !== node) return;
      await load(targetNode, true);
    } catch (e) {
      if (destroyed || targetNode !== node) return;
      cropError = errorMessage(e, "Could not apply crop.");
    } finally {
      if (!destroyed) applying = false;
    }
  }

  async function resetCrop() {
    if (!plane || applying || !canReset) return;
    cropError = "";
    // If the committed mesh is already at full bounds, simply reset the
    // unapplied preview draft without creating a no-op transaction.
    if (isCommittedFull) {
      setDraft({ ...FULL_CROP }, null);
      return;
    }
    const targetNode = node;
    applying = true;
    try {
      await cropImagePlane(targetNode, { ...FULL_CROP });
      if (destroyed || targetNode !== node) return;
      await load(targetNode, true);
    } catch (e) {
      if (destroyed || targetNode !== node) return;
      cropError = errorMessage(e, "Could not reset crop.");
    } finally {
      if (!destroyed) applying = false;
    }
  }

  const EDGES: { key: Edge; label: string; short: string }[] = [
    { key: "left", label: "Crop left percent", short: "L" },
    { key: "top", label: "Crop top percent", short: "T" },
    { key: "right", label: "Crop right percent", short: "R" },
    { key: "bottom", label: "Crop bottom percent", short: "B" },
  ];
</script>

{#if plane || readError}
  <Section
    title="Image crop"
    class="property-section image-crop-section"
    headerClass="component"
    data-section="image-crop"
    meta={plane ? summary : undefined}
    metaTitle={plane ? "Cropped width × height of the original image" : undefined}
  >
    {#snippet heading()}
      <h3 class="crop-heading"><Crop size={14} strokeWidth={1.75} aria-hidden="true" />Image crop</h3>
    {/snippet}

    {#if readError && !plane}
      <div class="crop-error" role="alert" data-crop-error>
        <TriangleAlert size={14} strokeWidth={1.75} aria-hidden="true" />
        <span class="crop-error-text">{readError}</span>
      </div>
      <div class="crop-actions">
        <Button small variant="outline" onclick={() => void load(node, true)} disabled={loading}>Retry</Button>
      </div>
    {:else if plane}
      <div class="crop-stage" class:is-dragging={dragging !== null} data-crop-preview>
        <div
          class="crop-frame"
          bind:this={frameEl}
          style:--aspect={aspect}
          data-crop-left={draft.left}
          data-crop-top={draft.top}
          data-crop-right={draft.right}
          data-crop-bottom={draft.bottom}
        >
          {#if imageSrc && !previewError}
            <img
              class="crop-image"
              class:pixelated={isPixelArt}
              src={imageSrc}
              alt="Uncropped texture"
              draggable="false"
              onload={onImageLoad}
              onerror={() => (previewError = true)}
            />
          {:else}
            <div class="crop-fallback" role="status">Preview unavailable</div>
          {/if}

          <div class="crop-scrims" aria-hidden="true">
            <div class="scrim" style:left="0%" style:top="0%" style:width="100%" style:height="{draft.top * 100}%"></div>
            <div class="scrim" style:left="0%" style:top="{draft.bottom * 100}%" style:width="100%" style:height="{(1 - draft.bottom) * 100}%"></div>
            <div class="scrim" style:left="0%" style:top="{draft.top * 100}%" style:width="{draft.left * 100}%" style:height="{(draft.bottom - draft.top) * 100}%"></div>
            <div class="scrim" style:left="{draft.right * 100}%" style:top="{draft.top * 100}%" style:width="{(1 - draft.right) * 100}%" style:height="{(draft.bottom - draft.top) * 100}%"></div>
          </div>

          <div
            class="crop-outline"
            style:left="{draft.left * 100}%"
            style:top="{draft.top * 100}%"
            style:width="{(draft.right - draft.left) * 100}%"
            style:height="{(draft.bottom - draft.top) * 100}%"
            aria-hidden="true"
          >
            <span class="grid-v a"></span>
            <span class="grid-v b"></span>
            <span class="grid-h a"></span>
            <span class="grid-h b"></span>
          </div>

          <button
            type="button"
            class="crop-move"
            data-crop-handle="move"
            aria-label="Move crop region"
            title={isDraftFull ? "Crop an edge first to move the region" : "Drag or use arrow keys to move the crop region"}
            disabled={applying || isDraftFull}
            style:left="{draft.left * 100}%"
            style:top="{draft.top * 100}%"
            style:width="{(draft.right - draft.left) * 100}%"
            style:height="{(draft.bottom - draft.top) * 100}%"
            onpointerdown={(e) => startDrag("move", e)}
            onkeydown={(e) => onHandleKey("move", e)}
          ></button>

          <div
            role="slider"
            tabindex={applying ? -1 : 0}
            class="crop-edge edge-left"
            class:active={dragging === "left"}
            data-crop-handle="left"
            aria-label="Crop left boundary"
            aria-orientation="horizontal"
            aria-valuemin={0}
            aria-valuemax={pct(draft.right - MIN_SIZE)}
            aria-valuenow={pct(draft.left)}
            aria-valuetext="{formatPct(draft.left)}%"
            style:left="{draft.left * 100}%"
            style:top="{draft.top * 100}%"
            style:height="{(draft.bottom - draft.top) * 100}%"
            onpointerdown={(e) => startDrag("left", e)}
            onkeydown={(e) => onHandleKey("left", e)}
          ></div>

          <div
            role="slider"
            tabindex={applying ? -1 : 0}
            class="crop-edge edge-right"
            class:active={dragging === "right"}
            data-crop-handle="right"
            aria-label="Crop right boundary"
            aria-orientation="horizontal"
            aria-valuemin={pct(draft.left + MIN_SIZE)}
            aria-valuemax={100}
            aria-valuenow={pct(draft.right)}
            aria-valuetext="{formatPct(draft.right)}%"
            style:left="{draft.right * 100}%"
            style:top="{draft.top * 100}%"
            style:height="{(draft.bottom - draft.top) * 100}%"
            onpointerdown={(e) => startDrag("right", e)}
            onkeydown={(e) => onHandleKey("right", e)}
          ></div>

          <div
            role="slider"
            tabindex={applying ? -1 : 0}
            class="crop-edge edge-top"
            class:active={dragging === "top"}
            data-crop-handle="top"
            aria-label="Crop top boundary"
            aria-orientation="vertical"
            aria-valuemin={0}
            aria-valuemax={pct(draft.bottom - MIN_SIZE)}
            aria-valuenow={pct(draft.top)}
            aria-valuetext="{formatPct(draft.top)}%"
            style:left="{draft.left * 100}%"
            style:top="{draft.top * 100}%"
            style:width="{(draft.right - draft.left) * 100}%"
            onpointerdown={(e) => startDrag("top", e)}
            onkeydown={(e) => onHandleKey("top", e)}
          ></div>

          <div
            role="slider"
            tabindex={applying ? -1 : 0}
            class="crop-edge edge-bottom"
            class:active={dragging === "bottom"}
            data-crop-handle="bottom"
            aria-label="Crop bottom boundary"
            aria-orientation="vertical"
            aria-valuemin={pct(draft.top + MIN_SIZE)}
            aria-valuemax={100}
            aria-valuenow={pct(draft.bottom)}
            aria-valuetext="{formatPct(draft.bottom)}%"
            style:left="{draft.left * 100}%"
            style:top="{draft.bottom * 100}%"
            style:width="{(draft.right - draft.left) * 100}%"
            onpointerdown={(e) => startDrag("bottom", e)}
            onkeydown={(e) => onHandleKey("bottom", e)}
          ></div>

          <button
            type="button"
            class="crop-corner corner-tl"
            class:active={dragging === "top-left"}
            data-crop-handle="top-left"
            aria-label="Crop top-left corner"
            disabled={applying}
            style:left="{draft.left * 100}%"
            style:top="{draft.top * 100}%"
            onpointerdown={(e) => startDrag("top-left", e)}
            onkeydown={(e) => onHandleKey("top-left", e)}
          ></button>

          <button
            type="button"
            class="crop-corner corner-tr"
            class:active={dragging === "top-right"}
            data-crop-handle="top-right"
            aria-label="Crop top-right corner"
            disabled={applying}
            style:left="{draft.right * 100}%"
            style:top="{draft.top * 100}%"
            onpointerdown={(e) => startDrag("top-right", e)}
            onkeydown={(e) => onHandleKey("top-right", e)}
          ></button>

          <button
            type="button"
            class="crop-corner corner-bl"
            class:active={dragging === "bottom-left"}
            data-crop-handle="bottom-left"
            aria-label="Crop bottom-left corner"
            disabled={applying}
            style:left="{draft.left * 100}%"
            style:top="{draft.bottom * 100}%"
            onpointerdown={(e) => startDrag("bottom-left", e)}
            onkeydown={(e) => onHandleKey("bottom-left", e)}
          ></button>

          <button
            type="button"
            class="crop-corner corner-br"
            class:active={dragging === "bottom-right"}
            data-crop-handle="bottom-right"
            aria-label="Crop bottom-right corner"
            disabled={applying}
            style:left="{draft.right * 100}%"
            style:top="{draft.bottom * 100}%"
            onpointerdown={(e) => startDrag("bottom-right", e)}
            onkeydown={(e) => onHandleKey("bottom-right", e)}
          ></button>
        </div>
      </div>

      <div class="crop-grid">
        {#each EDGES as edge (edge.key)}
          <label class="ui-field crop-field">
            <span class="crop-prefix" aria-hidden="true">{edge.short}</span>
            <input
              type="text"
              inputmode="decimal"
              aria-label={edge.label}
              data-crop-input={edge.key}
              disabled={applying}
              value={fieldText[edge.key]}
              onfocus={() => (focusedEdge = edge.key)}
              oninput={(e) => {
                const v = e.currentTarget.value;
                fieldText[edge.key] = v;
                applyEdgePercent(edge.key, v, false);
              }}
              onchange={(e) => applyEdgePercent(edge.key, e.currentTarget.value, true)}
              onblur={(e) => {
                focusedEdge = null;
                applyEdgePercent(edge.key, e.currentTarget.value, true);
              }}
              onkeydown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  applyEdgePercent(edge.key, e.currentTarget.value, true);
                  e.currentTarget.blur();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  fieldText[edge.key] = formatPct(draft[edge.key]);
                  e.currentTarget.blur();
                }
              }}
            />
            <span class="crop-unit" aria-hidden="true">%</span>
          </label>
        {/each}
      </div>

      <div class="crop-actions">
        <Button
          small
          variant="primary"
          class="crop-apply"
          data-crop-action="apply"
          disabled={!isDirty || applying}
          onclick={() => void applyCrop()}
          title="Apply the crop non-destructively (undo restores the previous crop)"
        >
          {#if applying}
            <LoaderCircle size={13} strokeWidth={1.75} class="spin" aria-hidden="true" />Applying…
          {:else}
            <Check size={13} strokeWidth={1.75} aria-hidden="true" />Apply crop
          {/if}
        </Button>
        <Button
          small
          variant="outline"
          data-crop-action="reset"
          disabled={!canReset || applying}
          onclick={() => void resetCrop()}
          title={isCommittedFull ? "Reset preview to full image bounds" : "Restore the full uncropped image"}
        >
          <RotateCcw size={13} strokeWidth={1.75} aria-hidden="true" />Reset
        </Button>
      </div>

      {#if cropError || readError}
        <div class="crop-error" role="alert" data-crop-error>
          <TriangleAlert size={14} strokeWidth={1.75} aria-hidden="true" />
          <span class="crop-error-text">{cropError || readError}</span>
          {#if cropError}
            <IconButton icon={X} label="Dismiss crop error" onclick={() => (cropError = "")} />
          {/if}
        </div>
      {/if}
    {/if}
  </Section>
{/if}

<style>
  .crop-heading {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font: inherit;
    min-width: 0;
  }

  .crop-stage {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 10px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background-color: var(--bg-sunken);
    background-image:
      linear-gradient(45deg, var(--hover) 25%, transparent 25%),
      linear-gradient(-45deg, var(--hover) 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, var(--hover) 75%),
      linear-gradient(-45deg, transparent 75%, var(--hover) 75%);
    background-size: 12px 12px;
    background-position: 0 0, 0 6px, 6px -6px, -6px 0;
    user-select: none;
  }

  .crop-frame {
    position: relative;
    width: min(100%, calc(200px * var(--aspect, 1)));
    aspect-ratio: var(--aspect, 1);
    max-height: 200px;
    min-height: 48px;
    touch-action: none;
  }

  .crop-image {
    width: 100%;
    height: 100%;
    display: block;
    object-fit: fill;
    pointer-events: none;
    user-select: none;
    border-radius: 1px;
  }

  .crop-image.pixelated {
    image-rendering: pixelated;
  }

  .crop-fallback {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    background: var(--bg-input);
  }

  .crop-scrims {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    border-radius: 1px;
  }

  .scrim {
    position: absolute;
    background: rgba(0, 0, 0, 0.5);
  }

  .crop-outline {
    position: absolute;
    box-sizing: border-box;
    border: 1.5px solid var(--accent);
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.7);
    pointer-events: none;
    z-index: 1;
  }

  .grid-v,
  .grid-h {
    position: absolute;
    background: rgba(255, 255, 255, 0.32);
    opacity: 0.45;
    transition: opacity 120ms ease;
  }
  .crop-stage.is-dragging .grid-v,
  .crop-stage.is-dragging .grid-h {
    opacity: 0.9;
  }
  .grid-v { top: 0; bottom: 0; width: 1px; }
  .grid-v.a { left: 33.333%; }
  .grid-v.b { left: 66.667%; }
  .grid-h { left: 0; right: 0; height: 1px; }
  .grid-h.a { top: 33.333%; }
  .grid-h.b { top: 66.667%; }

  .crop-move {
    position: absolute;
    z-index: 2;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: move;
  }
  .crop-move:disabled {
    cursor: default;
    pointer-events: none;
  }

  .crop-edge {
    position: absolute;
    z-index: 3;
    touch-action: none;
  }
  .crop-edge::after {
    content: "";
    position: absolute;
    border-radius: var(--radius-full);
    background: var(--raised);
    border: 1.5px solid var(--accent);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
    transition: transform 100ms ease, background 100ms ease;
  }
  .crop-edge:hover::after,
  .crop-edge.active::after,
  .crop-edge:focus-visible::after {
    background: var(--accent);
  }

  .edge-left,
  .edge-right {
    width: 12px;
    transform: translateX(-50%);
    cursor: ew-resize;
  }
  .edge-left::after,
  .edge-right::after {
    left: 50%;
    top: 50%;
    width: 4px;
    height: min(22px, 50%);
    min-height: 10px;
    transform: translate(-50%, -50%);
  }

  .edge-top,
  .edge-bottom {
    height: 12px;
    transform: translateY(-50%);
    cursor: ns-resize;
  }
  .edge-top::after,
  .edge-bottom::after {
    left: 50%;
    top: 50%;
    height: 4px;
    width: min(22px, 50%);
    min-width: 10px;
    transform: translate(-50%, -50%);
  }

  .crop-corner {
    position: absolute;
    z-index: 4;
    width: 16px;
    height: 16px;
    padding: 0;
    border: 0;
    background: transparent;
    transform: translate(-50%, -50%);
    touch-action: none;
  }
  .crop-corner::after {
    content: "";
    position: absolute;
    left: 50%;
    top: 50%;
    width: 9px;
    height: 9px;
    transform: translate(-50%, -50%);
    border-radius: 2px;
    border: 1.5px solid var(--accent);
    background: var(--raised);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
  }
  .crop-corner:hover::after,
  .crop-corner.active::after,
  .crop-corner:focus-visible::after {
    background: var(--accent);
  }
  .crop-corner:disabled {
    cursor: default;
  }
  .corner-tl,
  .corner-br {
    cursor: nwse-resize;
  }
  .corner-tr,
  .corner-bl {
    cursor: nesw-resize;
  }

  .crop-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .crop-field {
    gap: 4px;
    padding: 0 8px;
    font-variant-numeric: tabular-nums;
  }
  .crop-prefix,
  .crop-unit {
    flex: none;
    font-size: var(--text-sm);
    color: var(--fg-muted);
    user-select: none;
  }
  .crop-field input {
    flex: 1;
    width: 100%;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-md);
    outline: none;
    text-align: right;
  }

  .crop-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .crop-actions :global(.crop-apply) {
    flex: 1;
  }

  .crop-error {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 6px 8px;
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--danger) 10%, transparent);
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: 1.45;
  }
  .crop-error > :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .crop-error-text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  :global(.spin) {
    animation: iron-crop-spin 900ms linear infinite;
  }
  @keyframes iron-crop-spin {
    to { transform: rotate(360deg); }
  }
</style>
