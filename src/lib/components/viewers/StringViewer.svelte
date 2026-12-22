<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { beautify } from "$lib/utils/beautifier";
  import { highlightSyntax } from "$lib/utils/highlighter";
  import EditModal from "../EditModal.svelte";
  import { toasts } from "$lib/stores/toasts";

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  let rawValue = $state("");
  let size = $state(0);
  let truncated = $state(false);
  let formatted = $state("");
  let format = $state<string>("text");
  let highlighted = $derived(highlightSyntax(formatted, format));
  let editing = $state(false);
  let editValue = $state("");
  let saving = $state(false);

  async function load() {
    loading = true;
    error = null;
    try {
      const res = await invoke<{ value: string; size: number; truncated: boolean }>(
        "get_string_value",
        { connectionId, key },
      );
      rawValue = res.value;
      size = res.size;
      truncated = res.truncated;
      const result = beautify(rawValue);
      formatted = result.formatted;
      format = result.format;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function save(newValue: string) {
    saving = true;
    error = null;
    try {
      await invoke("set_string_value", { connectionId, key, value: newValue });
      rawValue = newValue;
      size = new TextEncoder().encode(newValue).length;
      const result = beautify(newValue);
      formatted = result.formatted;
      format = result.format;
      editing = false;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      throw e; // throw so the modal stays open if there's an error
    } finally {
      saving = false;
    }
  }

  function startEdit() {
    editing = true;
  }

  function cancelEdit() {
    editing = false;
  }

  async function copyValue() {
    try {
      await navigator.clipboard.writeText(rawValue);
      toasts.add(truncated ? "Shown part of the value copied" : "Value copied to clipboard", "success");
    } catch (e) {
      toasts.add("Failed to copy value", "error");
    }
  }

  $effect(() => {
    if (connectionId && key) {
      editing = false;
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
      <span class="vw-badge" data-format={format}>{format}</span>
      <span class="vw-count">{size.toLocaleString()} {size === 1 ? "byte" : "bytes"}</span>

      <div class="vw-actions">
        <button class="btn btn-secondary" onclick={copyValue}>
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path></svg>
          Copy
        </button>
        {#if !editing && !truncated}
          <button class="btn btn-primary" onclick={startEdit}>
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"></path></svg>
            Edit
          </button>
        {/if}
      </div>
    </div>

    {#if editing}
      <EditModal
        title="Edit String Value"
        initialValue={rawValue}
        onSave={save}
        onCancel={cancelEdit}
      />
    {/if}

    {#if truncated}
      <p class="vw-note">
        Showing the first {rawValue.length.toLocaleString()} characters of {size.toLocaleString()} bytes.
        Editing is disabled because saving would overwrite the full value with this part.
      </p>
    {/if}

    <pre class="vw-block"><code>{@html highlighted}</code></pre>
  {/if}
</div>

<style>
  /* Syntax Highlighting Themes */
  :global(.hl-key) { color: #9cdcfe; }
  :global(.hl-string) { color: #ce9178; }
  :global(.hl-number) { color: #b5cea8; }
  :global(.hl-boolean) { color: #569cd6; }
  :global(.hl-null) { color: #569cd6; font-style: italic; }
  :global(.hl-tag) { color: #569cd6; }
  :global(.hl-attr) { color: #9cdcfe; }

  :global(.light .hl-key) { color: #1d4ed8; }
  :global(.light .hl-string) { color: #b91c1c; }
  :global(.light .hl-number) { color: #15803d; }
  :global(.light .hl-boolean) { color: #0369a1; }
  :global(.light .hl-null) { color: #0369a1; }
  :global(.light .hl-tag) { color: #991b1b; }
  :global(.light .hl-attr) { color: #e11d48; }
</style>
