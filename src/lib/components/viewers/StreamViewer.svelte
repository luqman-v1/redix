<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";

  interface StreamEntry {
    id: string;
    fields: [string, string][];
  }

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  let entries = $state<StreamEntry[]>([]);
  let expanded = $state<Set<string>>(new Set());

  function toggleExpand(id: string) {
    const next = new Set(expanded);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    expanded = next;
  }

  async function load() {
    loading = true;
    error = null;
    try {
      entries = await invoke<StreamEntry[]>("get_stream_range", {
        connectionId,
        key,
        start: "-",
        end: "+",
        count: 100,
      });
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
      <span class="vw-count">{entries.length} {entries.length === 1 ? "entry" : "entries"}</span>
    </div>

    {#if entries.length === 0}
      <div class="state-msg">Stream is empty</div>
    {:else}
      <div class="entry-list">
        {#each entries as entry (entry.id)}
          {@const open = expanded.has(entry.id)}
          <div class="entry" class:open>
            <button class="entry-header" onclick={() => toggleExpand(entry.id)} aria-expanded={open}>
              <svg class="chevron" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="9 6 15 12 9 18"></polyline></svg>
              <code class="entry-id">{entry.id}</code>
              <span class="field-count">{entry.fields.length} {entry.fields.length === 1 ? "field" : "fields"}</span>
            </button>
            {#if open}
              <table class="field-table">
                <tbody>
                  {#each entry.fields as [field, value] (field)}
                    <tr>
                      <td class="col-field"><code>{field}</code></td>
                      <td class="col-value"><code>{value}</code></td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  .entry-list {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    overflow-y: auto;
    flex: 0 1 auto;
    min-height: 0;
  }

  .entry {
    background: var(--md-surface-container-low);
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-md);
    overflow: hidden;
  }

  .entry-header {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: 100%;
    min-height: 3rem;
    padding: 0.625rem 1.25rem;
    border: none;
    border-radius: 0;
    background: none;
    color: var(--md-on-surface);
    cursor: pointer;
    font-size: var(--md-type-body-md);
    text-align: left;
  }

  .entry-header:hover {
    background: color-mix(in srgb, var(--md-on-surface) 6%, transparent);
  }

  .entry-header:focus-visible {
    outline: 2px solid var(--md-primary);
    outline-offset: -2px;
  }

  .chevron {
    flex-shrink: 0;
    color: var(--md-on-surface-variant);
    transition: transform var(--md-motion-standard);
  }

  .entry.open .chevron {
    transform: rotate(90deg);
  }

  .entry-id {
    font-family: var(--font-mono);
    font-size: var(--md-type-body-md);
    font-weight: 500;
    color: var(--md-primary);
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .field-count {
    color: var(--md-on-surface-variant);
    font-size: var(--md-type-body-sm);
    white-space: nowrap;
  }

  .field-table {
    width: 100%;
    border-collapse: collapse;
    border-top: 1px solid var(--md-outline-variant);
    font-size: var(--md-type-body-md);
  }

  .field-table td {
    padding: 0.625rem 1.25rem;
    border-bottom: 1px solid var(--md-outline-variant);
    vertical-align: top;
  }

  .field-table tbody tr:last-child td {
    border-bottom: none;
  }

  .field-table tbody tr:hover {
    background: color-mix(in srgb, var(--md-on-surface) 6%, transparent);
  }

  .field-table code {
    font-family: var(--font-mono);
    font-size: var(--md-type-body-md);
    word-break: break-all;
    white-space: pre-wrap;
  }

  .col-field {
    width: 30%;
    min-width: 140px;
    color: var(--md-on-surface-variant);
  }
</style>
