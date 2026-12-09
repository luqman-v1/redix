<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  let count = $state(0);

  async function load() {
    loading = true;
    error = null;
    try {
      count = await invoke<number>("get_hyperloglog_count", { connectionId, key });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (connectionId && key) {
      load();
    }
  });
</script>

<div class="viewer vw">
  {#if loading}
    <div class="state-msg">Loading...</div>
  {:else if error}
    <div class="error">{error}</div>
  {:else}
    <div class="vw-stat">
      <span class="vw-stat-label">Estimated cardinality</span>
      <span class="vw-stat-value">{count.toLocaleString()}</span>
    </div>
  {/if}
</div>
