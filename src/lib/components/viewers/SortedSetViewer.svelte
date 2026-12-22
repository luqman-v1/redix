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
  type SortedSetPage = { entries: [string, number][]; total: number };

  let entries = $state<[string, number][]>([]);
  let total = $state(0);
  let loadingMore = $state(false);
  let loadId = 0;
  let sortField = $state<"member" | "score">("score");
  let sortAsc = $state(true);

  let sorted = $derived.by(() => {
    const copy = [...entries];
    copy.sort((a, b) => {
      const cmp =
        sortField === "score" ? a[1] - b[1] : a[0].localeCompare(b[0]);
      return sortAsc ? cmp : -cmp;
    });
    return copy;
  });

  function toggleSort(field: "member" | "score") {
    if (sortField === field) {
      sortAsc = !sortAsc;
    } else {
      sortField = field;
      sortAsc = true;
    }
  }

  // Pages follow the set's own order (lowest score first); the column sort
  // below only reorders what is already loaded.
  async function load() {
    const id = ++loadId;
    loading = true;
    error = null;
    try {
      const page = await invoke<SortedSetPage>("get_sorted_set_page", { connectionId, key, start: 0 });
      if (id !== loadId) return;
      entries = page.entries;
      total = page.total;
    } catch (e) {
      if (id === loadId) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (id === loadId) loading = false;
    }
  }

  async function loadMore() {
    if (loadingMore || entries.length >= total) return;
    const id = loadId;
    loadingMore = true;
    try {
      const page = await invoke<SortedSetPage>("get_sorted_set_page", {
        connectionId,
        key,
        start: entries.length,
      });
      if (id !== loadId) return;
      // A write between pages can shift ranks and repeat a member.
      const seen = new Set(entries.map(([member]) => member));
      entries = [...entries, ...page.entries.filter(([member]) => !seen.has(member))];
      total = page.total;
    } catch (e) {
      toasts.add(String(e), "error");
    } finally {
      loadingMore = false;
    }
  }

  async function handleDelete(member: string) {
    try {
      await invoke("del_sorted_set_member", { connectionId, key, member });
      await load();
    } catch (e) {
      toasts.add(String(e), "error");
    }
  }

  async function handleImportCsv() {
    const rows = await importCsv();
    if (!rows || rows.length === 0) return;

    // Optional: skip header
    let startIdx = 0;
    if (rows[0].length >= 1 && (rows[0][0].toLowerCase() === 'score' || (rows[0].length >= 2 && rows[0][1].toLowerCase() === 'member'))) {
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
          if (row.length < 2) return Promise.resolve();
          const score = parseFloat(row[0]);
          if (isNaN(score)) return Promise.resolve();
          return invoke("add_sorted_set", { connectionId, key, score, member: row[1] });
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

<div class="viewer vw">
  {#if loading}
    <div class="state-msg">Loading...</div>
  {:else if error}
    <div class="error">{error}</div>
  {:else}
    <div class="vw-toolbar">
      <span class="vw-count">
        {#if entries.length < total}
          {entries.length.toLocaleString()} of {total.toLocaleString()} members
        {:else}
          {entries.length} {entries.length === 1 ? "member" : "members"}
        {/if}
      </span>

      <div class="vw-actions">
        <CsvActions
          onimport={handleImportCsv}
          onexport={() => exportCsv(`${key.split(':').pop()}_zset`, ['Score', 'Member'], sorted.map(row => [String(row[1]), row[0]]))}
          exportTitle={entries.length < total ? `Exports only the ${entries.length.toLocaleString()} loaded members` : "Export to CSV"}
        />
      </div>
    </div>

    {#if entries.length === 0}
      <div class="state-msg">Sorted set is empty</div>
    {:else}
      <div class="vw-table-wrap">
        <table class="data-table vw-table">
          <thead>
            <tr>
              <th class="vw-sortable vw-col-score" onclick={() => toggleSort("score")}>
                Score {sortField === "score" ? (sortAsc ? "↑" : "↓") : ""}
              </th>
              <th class="vw-sortable" onclick={() => toggleSort("member")}>
                Member {sortField === "member" ? (sortAsc ? "↑" : "↓") : ""}
              </th>
            </tr>
          </thead>
          <tbody>
            {#each sorted as [member, score] (member)}
              <tr>
                <td class="vw-col-score"><code>{score}</code></td>
                <td><div class="vw-cell-value"><SyntaxValue value={member} /></div></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}

    {#if entries.length < total}
      <div class="vw-more">
        <button class="btn btn-secondary" onclick={loadMore} disabled={loadingMore}>
          {loadingMore ? "Loading..." : "Load more members"}
        </button>
        <span class="vw-note">Sorting only reorders the loaded members.</span>
      </div>
    {/if}
  {/if}
</div>
