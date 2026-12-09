<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toHex } from "$lib/utils/beautifier";

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  let rawValue = $state("");
  let hexValue = $state("");

  async function load() {
    loading = true;
    error = null;
    try {
      rawValue = await invoke<string>("get_string_value", { connectionId, key });
      hexValue = toHex(rawValue);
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
    <div class="vw-toolbar">
      <span class="vw-count">{rawValue.length.toLocaleString()} {rawValue.length === 1 ? "byte" : "bytes"}</span>
    </div>
    <pre class="vw-block"><code>{hexValue}</code></pre>
    <p class="vw-note">Full bitmap visualization not yet implemented. Showing hex dump.</p>
  {/if}
</div>
