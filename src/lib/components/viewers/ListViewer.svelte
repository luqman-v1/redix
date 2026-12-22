<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toasts } from "$lib/stores/toasts";
  import SyntaxValue from "./SyntaxValue.svelte";
  import CsvActions from "./CsvActions.svelte";
  import { exportCsv, importCsv } from "$lib/utils/csv";

  interface Props {
    connectionId: string;
    key: string;
  }

  let { connectionId, key }: Props = $props();

  let loading = $state(true);
  let error = $state<string | null>(null);
  type ListPage = { items: string[]; total: number };

  let items = $state<string[]>([]);
  let total = $state(0);
  let loadingMore = $state(false);
  let loadId = 0;
  let pushValue = $state("");
  let pushing = $state(false);

  // Reads one LRANGE page at a time; a long list is never pulled in one command.
  async function load() {
    const id = ++loadId;
    loading = true;
    error = null;
    try {
      const page = await invoke<ListPage>("get_list_page", { connectionId, key, start: 0 });
      if (id !== loadId) return;
      items = page.items;
      total = page.total;
    } catch (e) {
      if (id === loadId) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (id === loadId) loading = false;
    }
  }

  async function loadMore() {
    if (loadingMore || items.length >= total) return;
    const id = loadId;
    loadingMore = true;
    try {
      const page = await invoke<ListPage>("get_list_page", { connectionId, key, start: items.length });
      if (id !== loadId) return;
      items = [...items, ...page.items];
      total = page.total;
    } catch (e) {
      toasts.add(String(e), "error");
    } finally {
      loadingMore = false;
    }
  }

  async function pushItem(side: "left" | "right") {
    if (!pushValue.trim()) return;
    pushing = true;
    try {
      await invoke("list_push", { connectionId, key, value: pushValue.trim(), side });
      pushValue = "";
      await load();
    } catch (e) {
      toasts.add(String(e), "error");
    } finally {
      pushing = false;
    }
  }

  async function handleImportCsv() {
    const rows = await importCsv();
    if (!rows || rows.length === 0) return;

    // Optional: skip header
    let startIdx = 0;
    if (rows[0].length >= 1 && (rows[0][0].toLowerCase() === 'value' || (rows[0].length >= 2 && rows[0][1].toLowerCase() === 'value'))) {
      startIdx = 1;
    }

    loading = true;
    try {
      const chunks = [];
      for (let i = startIdx; i < rows.length; i += 50) {
        chunks.push(rows.slice(i, i + 50));
      }

      for (const chunk of chunks) {
        // We push right for all imported items
        await Promise.all(chunk.map(row => {
          const val = row.length >= 2 ? row[1] : row[0];
          if (val !== undefined && val !== "") {
            return invoke("list_push", { connectionId, key, value: val, side: "right" });
          }
          return Promise.resolve();
        }));
      }
      toasts.add(`Imported ${rows.length - startIdx} items successfully`, "success");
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

<div class="viewer vw">
  {#if loading}
    <div class="state-msg">Loading...</div>
  {:else if error}
    <div class="error">{error}</div>
  {:else}
    <div class="vw-toolbar">
      <div class="vw-field">
        <input
          class="vw-input"
          type="text"
          bind:value={pushValue}
          placeholder="New item value..."
          aria-label="New item value"
          onkeydown={(e) => e.key === "Enter" && pushItem("right")}
        />
      </div>
      <button class="btn btn-secondary" onclick={() => pushItem("left")} disabled={pushing || !pushValue.trim()}>
        Push Head
      </button>
      <button class="btn btn-primary" onclick={() => pushItem("right")} disabled={pushing || !pushValue.trim()}>
        Push Tail
      </button>
      <span class="vw-count">
        {#if items.length < total}
          {items.length.toLocaleString()} of {total.toLocaleString()} items
        {:else}
          {items.length} {items.length === 1 ? "item" : "items"}
        {/if}
      </span>

      <div class="vw-actions">
        <CsvActions
          onimport={handleImportCsv}
          onexport={() => exportCsv(`${key.split(':').pop()}_list`, ['Index', 'Value'], items.map((item, i) => [String(i), item]))}
          exportTitle={items.length < total ? `Exports only the ${items.length.toLocaleString()} loaded items` : "Export to CSV"}
        />
      </div>
    </div>

    {#if items.length === 0}
      <div class="state-msg">List is empty</div>
    {:else}
      <div class="vw-table-wrap">
        <table class="data-table vw-table">
          <thead>
            <tr>
              <th class="vw-col-index">Index</th>
              <th>Value</th>
            </tr>
          </thead>
          <tbody>
            {#each items as item, i (i)}
              <tr>
                <td class="vw-col-index"><code>{i}</code></td>
                <td><div class="vw-cell-value"><SyntaxValue value={item} /></div></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}

    {#if items.length < total}
      <div class="vw-more">
        <button class="btn btn-secondary" onclick={loadMore} disabled={loadingMore}>
          {loadingMore ? "Loading..." : "Load more items"}
        </button>
      </div>
    {/if}
  {/if}
</div>
