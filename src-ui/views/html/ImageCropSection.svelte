<script lang="ts">
  import { getContext } from "svelte";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import { controllerManager } from "../../controller-manager.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Section from "../../lib/ui/Section.svelte";

  let { node }: { node: string } = $props();
  const panelOf = getContext<() => string>("iron-panel");
  let image = $state(false);
  let error = $state("");
  const doc = controllerManager.docClient;

  $effect(() => {
    const id = node;
    image = false;
    error = "";
    return doc.subscribe<Record<string, string>>(
      { op: "leaf_json", nodes: [id], leaf: "mesh.asset" },
      values => { image = values[id] === "image"; },
      undefined,
      panelOf?.(),
    );
  });

  async function reset() {
    const id = node;
    error = "";
    try {
      const result = await doc.command({
        op: "author", verb: "reset_crop", args: JSON.stringify({ node: id }),
      });
      if (!result.ok) throw new Error(result.error ?? "Could not reset crop");
    } catch (e) {
      if (id === node) error = String(e);
    }
  }
</script>

{#if image}
  <Section title="Image crop" class="property-section" headerClass="component" data-section="image-crop">
    <p>Drag the handles on the image to crop it.</p>
    <Button small variant="outline" data-crop-action="reset" onclick={reset}>
      <RotateCcw size={13} aria-hidden="true" />Reset crop
    </Button>
    {#if error}<p role="alert">{error}</p>{/if}
  </Section>
{/if}
