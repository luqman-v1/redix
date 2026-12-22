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
  // A hex dump renders three characters per byte, so keep the read small.
  const MAX_BITMAP_BYTES = 64 * 1024;

  let rawValue = $state("");
  let size = $state(0);
  let truncated = $state(false);
  let hexValue = $state("");

  async function load() {
    loading = true;
    error = null;
    try {
      const res = await invoke<{ value: string; size: number; truncated: boolean }>(
        "get_string_value",
        { connectionId, key, maxBytes: MAX_BITMAP_BYTES },
      );
      rawValue = res.value;
      size = res.size;
      truncated = res.truncated;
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
      <span class="vw-count">{size.toLocaleString()} {size === 1 ? "byte" : "bytes"}</span>
    </div>
    <pre class="vw-block"><code>{hexValue}</code></pre>
    <p class="vw-note">
      Full bitmap visualization not yet implemented. Showing hex dump{truncated
        ? ` of the first ${MAX_BITMAP_BYTES.toLocaleString()} bytes`
        : ""}.
    </p>
  {/if}
</div>
