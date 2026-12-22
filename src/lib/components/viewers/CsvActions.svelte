<script lang="ts">
  interface Props {
    onimport: () => void;
    onexport: () => void;
    exportTitle?: string;
  }

  let { onimport, onexport, exportTitle = "Export to CSV" }: Props = $props();
</script>

<button class="btn btn-secondary" onclick={onimport} title="Import from CSV">
  <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="7 10 12 15 17 10"></polyline><line x1="12" y1="15" x2="12" y2="3"></line></svg>
  Import CSV
</button>
<button class="btn btn-secondary" onclick={onexport} title={exportTitle}>
  <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="17 8 12 3 7 8"></polyline><line x1="12" y1="3" x2="12" y2="15"></line></svg>
  Export CSV
</button>
