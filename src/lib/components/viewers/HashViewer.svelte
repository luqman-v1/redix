<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import EditModal from "../EditModal.svelte";
  import PromptModal from "../PromptModal.svelte";
  import SyntaxValue from "./SyntaxValue.svelte";
  import CsvActions from "./CsvActions.svelte";
  import { toasts } from "$lib/stores/toasts";
  import { exportCsv, importCsv } from "$lib/utils/csv";

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  type HashPage = { cursor: number; entries: [string, string][]; total: number };

  let entries = $state<[string, string][]>([]);
  let cursor = $state(0);
  let total = $state(0);
  let loadingMore = $state(false);
  let filter = $state("");
  let loadId = 0;

  let filtered = $derived(
    filter
      ? entries.filter(
          ([f, v]) =>
            f.toLowerCase().includes(filter.toLowerCase()) ||
            v.toLowerCase().includes(filter.toLowerCase())
        )
      : entries
  );

  // Reads one HSCAN page at a time; a big hash is never pulled in one command.
  async function load() {
    const id = ++loadId;
    loading = true;
    error = null;
    try {
      const page = await invoke<HashPage>("get_hash_page", { connectionId, key, cursor: 0 });
      if (id !== loadId) return;
      entries = page.entries;
      cursor = page.cursor;
      total = page.total;
    } catch (e) {
      if (id === loadId) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (id === loadId) loading = false;
    }
  }

  async function loadMore() {
    if (loadingMore || cursor === 0) return;
    const id = loadId;
    loadingMore = true;
    try {
      const page = await invoke<HashPage>("get_hash_page", { connectionId, key, cursor });
      if (id !== loadId) return;
      // HSCAN may repeat a field across pages.
      const seen = new Set(entries.map(([field]) => field));
      entries = [...entries, ...page.entries.filter(([field]) => !seen.has(field))];
      cursor = page.cursor;
      total = page.total;
    } catch (e) {
      toasts.add(String(e), "error");
    } finally {
      loadingMore = false;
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

<div class="viewer vw">
  {#if loading}
    <div class="state-msg">Loading...</div>
  {:else if error}
    <div class="error">{error}</div>
  {:else}
    <div class="vw-toolbar">
      <label class="vw-field with-icon">
        <svg class="vw-field-icon" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"></circle><line x1="21" y1="21" x2="16.5" y2="16.5"></line></svg>
        <input
          class="vw-input"
          type="text"
          bind:value={filter}
          placeholder="Filter fields..."
          aria-label="Filter fields"
        />
      </label>
      <span class="vw-count">
        {#if filter}
          {filtered.length} of {entries.length} loaded
        {:else if cursor !== 0}
          {entries.length.toLocaleString()} of {total.toLocaleString()} fields
        {:else}
          {entries.length} {entries.length === 1 ? "field" : "fields"}
        {/if}
      </span>

      <div class="vw-actions">
        <CsvActions
          onimport={handleImportCsv}
          onexport={() => exportCsv(`${key.split(':').pop()}_hash`, ['Field', 'Value'], filtered)}
          exportTitle={cursor !== 0 ? `Exports only the ${entries.length.toLocaleString()} loaded fields` : "Export to CSV"}
        />
        <button class="btn btn-primary" onclick={() => addingField = true}>
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="12" y1="5" x2="12" y2="19"></line><line x1="5" y1="12" x2="19" y2="12"></line></svg>
          Add Field
        </button>
      </div>
    </div>

    {#if filtered.length === 0}
      <div class="state-msg">No fields found</div>
    {:else}
      <div class="vw-table-wrap">
        <table class="data-table vw-table">
          <thead>
            <tr>
              <th class="vw-col-field">Field</th>
              <th>Value</th>
              <th class="vw-col-actions"><span class="sr-only">Actions</span></th>
            </tr>
          </thead>
          <tbody>
            {#each filtered as [field, value] (field)}
              <tr>
                <td class="vw-col-field"><code>{field}</code></td>
                <td>
                  <div class="vw-cell-value"><SyntaxValue {value} /></div>
                </td>
                <td class="vw-col-actions">
                  <div class="vw-row-actions">
                    <button class="icon-btn" onclick={() => { editingField = field; editingValue = value; }} title="Edit field" aria-label="Edit field {field}"><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"></path></svg></button>
                    <button class="icon-btn danger" onclick={() => handleDeleteField(field)} title="Delete field" aria-label="Delete field {field}"><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path></svg></button>
                  </div>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}

    {#if cursor !== 0}
      <div class="vw-more">
        <button class="btn btn-secondary" onclick={loadMore} disabled={loadingMore}>
          {loadingMore ? "Loading..." : "Load more fields"}
        </button>
        {#if filter}
          <span class="vw-note">The filter only searches the loaded fields.</span>
        {/if}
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
