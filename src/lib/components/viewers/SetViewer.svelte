<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toasts } from "$lib/stores/toasts";
  import SyntaxValue from "./SyntaxValue.svelte";
  import { exportCsv, importCsv } from "$lib/utils/csv";

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  let members = $state<string[]>([]);
  let filter = $state("");
  let newMember = $state("");
  let mutating = $state(false);

  let filtered = $derived(
    filter
      ? members.filter((m) => m.toLowerCase().includes(filter.toLowerCase()))
      : members
  );

  async function load() {
    loading = true;
    error = null;
    try {
      members = await invoke<string[]>("get_set_members", { connectionId, key });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function addMember() {
    if (!newMember.trim()) return;
    mutating = true;
    error = null;
    try {
      await invoke("add_set_member", { connectionId, key, member: newMember });
      newMember = "";
      await load();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      mutating = false;
    }
  }

  async function removeMember(member: string) {
    mutating = true;
    error = null;
    try {
      await invoke("del_set_member", { connectionId, key, member });
      await load();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      mutating = false;
    }
  }

  async function handleImportCsv() {
    const rows = await importCsv();
    if (!rows || rows.length === 0) return;

    // Optional: skip header
    let startIdx = 0;
    if (rows[0].length >= 1 && (rows[0][0].toLowerCase() === 'member' || (rows[0].length >= 2 && rows[0][1].toLowerCase() === 'member'))) {
      startIdx = 1;
    }

    loading = true;
    try {
      const chunks = [];
      for (let i = startIdx; i < rows.length; i += 50) {
        chunks.push(rows.slice(i, i + 50));
      }

      for (const chunk of chunks) {
        await Promise.all(chunk.map(row => {
          const val = row.length >= 2 ? row[1] : row[0];
          if (val !== undefined && val !== "") {
            return invoke("add_set_member", { connectionId, key, member: val });
          }
          return Promise.resolve();
        }));
      }
      toasts.add(`Imported ${rows.length - startIdx} members successfully`, "success");
      await load();
    } catch (e) {
      toasts.add("Import failed: " + String(e), "error");
      loading = false;
    }
  }

  $effect(() => {
    if (connectionId && key) {
      load();
    }
  });
</script>

<div class="viewer">
  {#if loading}
    <div class="state-msg">Loading...</div>
  {:else if error}
    <div class="error">{error}</div>
  {:else}
    <div class="toolbar">
      <input
        class="filter-input"
        type="text"
        bind:value={filter}
        placeholder="Filter members..."
      />
      <button 
        class="btn btn-secondary" 
        style="margin-left: auto;"
        onclick={handleImportCsv}
        title="Import from CSV"
      >
        &#128194; Import CSV
      </button>
      <button 
        class="btn btn-secondary" 
        onclick={() => exportCsv(`${key.split(':').pop()}_set`, ['Member'], filtered.map(m => [m]))}
        title="Export to CSV"
      >
        &#128190; Export CSV
      </button>
      <span class="count">{filtered.length} / {members.length}</span>
    </div>

    <div class="add-row">
      <input
        class="add-input"
        type="text"
        bind:value={newMember}
        placeholder="New member..."
        onkeydown={(e) => e.key === "Enter" && addMember()}
      />
      <button class="btn btn-primary" onclick={addMember} disabled={mutating || !newMember.trim()}>
        Add
      </button>
    </div>

    {#if filtered.length === 0}
      <div class="state-msg">No members found</div>
    {:else}
      <ul class="member-list">
        {#each filtered as member (member)}
          <li class="member-item">
            <span class="member-value"><SyntaxValue value={member} /></span>
            <button
              class="btn btn-danger"
              onclick={() => removeMember(member)}
              disabled={mutating}
              title="Remove member"
            >
              x
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>

<style>
  .viewer {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-height: 0;
    padding: 0.75rem;
  }

  .state-msg {
    color: var(--md-on-surface-variant);
    font-size: 0.8125rem;
    text-align: center;
    padding: 1rem 0;
  }

  .error {
    color: var(--md-error);
    font-size: 0.8125rem;
    padding: 0.25rem 0;
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .filter-input {
    flex: 1;
    padding: 0.25rem 0.5rem;
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-sm);
    background: var(--md-surface-container-highest);
    color: var(--md-on-surface);
    font-size: 0.8125rem;
    outline: none;
  }

  .filter-input:focus {
    border-color: var(--md-primary);
  }

  .count {
    color: var(--md-on-surface-variant);
    font-size: 0.6875rem;
    white-space: nowrap;
  }

  .add-row {
    display: flex;
    gap: 0.375rem;
  }

  .add-input {
    flex: 1;
    padding: 0.25rem 0.5rem;
    border: 1px solid var(--md-outline-variant);
    border-radius: var(--md-shape-sm);
    background: var(--md-surface-container-highest);
    color: var(--md-on-surface);
    font-size: 0.8125rem;
    outline: none;
  }

  .add-input:focus {
    border-color: var(--md-primary);
  }

  .btn {
    min-height: 2rem;
    padding: 0.375rem 1rem;
    font-size: var(--md-type-label-md);
  }





  .member-list {
    list-style: none;
    margin: 0;
    padding: 0.5rem;
    overflow-y: auto;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    background: color-mix(in srgb, var(--md-surface-container) 30%, transparent);
    border: 1px solid color-mix(in srgb, var(--md-outline-variant) 50%, transparent);
    border-radius: var(--md-shape-md);
    box-shadow: var(--md-elev-1);
  }

  .member-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.25rem 0.5rem;
    background: var(--md-surface-container-high);
    border-radius: var(--md-shape-xs);
  }

  .member-value {
    font-family: monospace;
    font-size: 0.8125rem;
    word-break: break-all;
    flex: 1;
    min-width: 0;
  }
</style>
