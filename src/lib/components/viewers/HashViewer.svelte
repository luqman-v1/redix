<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import EditModal from "../EditModal.svelte";
  import PromptModal from "../PromptModal.svelte";
  import SyntaxValue from "./SyntaxValue.svelte";
  import { toasts } from "$lib/stores/toasts";
  import { exportCsv, importCsv } from "$lib/utils/csv";

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  let entries = $state<[string, string][]>([]);
  let filter = $state("");

  let filtered = $derived(
    filter
      ? entries.filter(
          ([f, v]) =>
            f.toLowerCase().includes(filter.toLowerCase()) ||
            v.toLowerCase().includes(filter.toLowerCase())
        )
      : entries
  );

  async function load() {
    loading = true;
    error = null;
    try {
      entries = await invoke<[string, string][]>("get_hash_all", { connectionId, key });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  let editingField = $state<string | null>(null);
  let editingValue = $state<string>("");
  let addingField = $state(false);

  async function handleSaveField(value: string, newKeyName?: string) {
    if (!editingField) return;
    try {
      if (newKeyName && newKeyName !== editingField) {
        // field renamed
        await invoke("set_hash_field", { connectionId, key, field: newKeyName, value });
        await invoke("del_hash_field", { connectionId, key, fields: [editingField] });
      } else {
        await invoke("set_hash_field", { connectionId, key, field: editingField, value });
      }
      editingField = null;
      await load();
    } catch (e) {
      toasts.add(String(e), "error");
      throw e;
    }
  }

  async function handleImportCsv() {
    const rows = await importCsv();
    if (!rows || rows.length === 0) return;

    // Optional: skip header
    let startIdx = 0;
    if (rows[0].length >= 2 && rows[0][0].toLowerCase() === 'field' && rows[0][1].toLowerCase() === 'value') {
      startIdx = 1;
    }

    loading = true;
    try {
      // Chunking to avoid overwhelming the IPC
      const chunks = [];
      for (let i = startIdx; i < rows.length; i += 50) {
        chunks.push(rows.slice(i, i + 50));
      }

      for (const chunk of chunks) {
        await Promise.all(chunk.map(row => {
          if (row.length < 2) return Promise.resolve();
          return invoke("set_hash_field", { connectionId, key, field: row[0], value: row[1] });
        }));
      }
      toasts.add(`Imported ${rows.length - startIdx} fields successfully`, "success");
      await load();
    } catch (e) {
      toasts.add("Import failed: " + String(e), "error");
      loading = false;
    }
  }

  async function handleAddField(fieldName: string) {
    if (!fieldName.trim()) return;
    addingField = false;
    editingField = fieldName.trim();
    editingValue = "";
  }

  async function handleDeleteField(field: string) {
    if (!confirm(`Delete field "${field}"?`)) return;
    try {
      await invoke("del_hash_field", { connectionId, key, field });
      await load();
    } catch (e) {
      toasts.add(String(e), "error");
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
      <button class="btn btn-primary" onclick={() => addingField = true}>+ Add Field</button>
      <input
        class="filter-input"
        type="text"
        bind:value={filter}
        placeholder="Filter fields..."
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
        onclick={() => exportCsv(`${key.split(':').pop()}_hash`, ['Field', 'Value'], filtered)}
        title="Export to CSV"
      >
        &#128190; Export CSV
      </button>
      <span class="count">{filtered.length} / {entries.length} fields</span>
    </div>

    {#if filtered.length === 0}
      <div class="state-msg">No fields found</div>
    {:else}
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th class="col-field">Field</th>
              <th class="col-value">Value</th>
              <th class="col-actions"></th>
            </tr>
          </thead>
          <tbody>
            {#each filtered as [field, value] (field)}
              <tr>
                <td class="col-field"><code>{field}</code></td>
                <td class="col-value">
                  <div class="val-content"><SyntaxValue {value} /></div>
                </td>
                <td class="col-actions">
                  <button class="icon-btn" onclick={() => { editingField = field; editingValue = value; }} title="Edit"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"></path></svg></button>
                  <button class="icon-btn danger" onclick={() => handleDeleteField(field)} title="Delete"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path></svg></button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}

    {#if editingField}
      <EditModal
        title={`Edit Field: ${editingField}`}
        initialKeyName={editingField}
        initialValue={editingValue}
        onSave={handleSaveField}
        onCancel={() => editingField = null}
      />
    {/if}

    {#if addingField}
      <PromptModal
        title="New Field Name"
        placeholder="field_name"
        onSave={handleAddField}
        onCancel={() => addingField = false}
      />
    {/if}
  {/if}
</div>

<style>
  .viewer {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-height: 0;
    padding: 0.375rem 0.625rem;
  }

  .state-msg {
    color: var(--md-on-surface-variant);
    font-size: 0.75rem;
    text-align: center;
    padding: 1rem 0;
  }

  .error {
    color: var(--md-error);
    font-size: 0.75rem;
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
    font-size: 0.75rem;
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

  .table-wrap {
    overflow: auto;
    flex: 1;
    min-height: 0;
    background: color-mix(in srgb, var(--md-surface-container) 30%, transparent);
    border: 1px solid color-mix(in srgb, var(--md-outline-variant) 50%, transparent);
    border-radius: var(--md-shape-md);
    box-shadow: var(--md-elev-1);
  }

  .data-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.75rem;
  }

  .data-table th {
    text-align: left;
    padding: 0.375rem 0.625rem;
    border-bottom: 1px solid var(--md-outline-variant);
    color: var(--md-on-surface-variant);
    font-weight: 600;
    font-size: 0.6875rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    position: sticky;
    top: 0;
    background: var(--md-surface-container);
  }

  .data-table td {
    padding: 0.375rem 0.625rem;
    border-bottom: 1px solid var(--md-outline-variant);
    vertical-align: top;
  }

  .data-table tbody tr {
    transition: background-color 0.15s;
  }

  .data-table tbody tr:hover {
    background-color: var(--md-surface-container);
  }

  .data-table code {
    font-family: var(--font-mono);
    font-size: 0.75rem;
    word-break: break-all;
  }

  .col-field {
    width: 30%;
    min-width: 120px;
  }

  .col-actions {
    width: 80px;
    text-align: right;
  }

  .val-content {
    max-height: 100px;
    overflow-y: auto;
  }

  .btn {
    min-height: 2rem;
    padding: 0.375rem 1rem;
    font-size: var(--md-type-label-md);
  }



  .icon-btn {
    width: 2rem;
    height: 2rem;
  }



</style>
