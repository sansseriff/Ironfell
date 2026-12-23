<script lang="ts">
  // What went wrong with an action whose menu has already closed.
  import { AlertDialog } from "bits-ui";
  let { problem = $bindable(""), title, onClose }: { problem?: string; title: string; onClose?: () => void } = $props();
</script>

<AlertDialog.Root open={!!problem} onOpenChange={(o) => { if (!o) { problem = ""; onClose?.(); } }}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="ui-dialog-overlay" />
    <AlertDialog.Content class="ui-dialog" data-problem>
      <AlertDialog.Title class="ui-dialog-title">{title}</AlertDialog.Title>
      <div class="ui-dialog-body"><AlertDialog.Description class="ui-dialog-description">{problem}</AlertDialog.Description></div>
      <div class="ui-dialog-actions"><AlertDialog.Cancel class="ui-button is-primary">OK</AlertDialog.Cancel></div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
