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
  type SetPage = { cursor: number; members: string[]; total: number };

  let members = $state<string[]>([]);
  let cursor = $state(0);
  let total = $state(0);
  let loadingMore = $state(false);
  let loadId = 0;
  let filter = $state("");
  let newMember = $state("");
  let mutating = $state(false);

  let filtered = $derived(
    filter
      ? members.filter((m) => m.toLowerCase().includes(filter.toLowerCase()))
      : members
  );

  // Reads one SSCAN page at a time; a big set is never pulled in one command.
  async function load() {
    const id = ++loadId;
    loading = true;
    error = null;
    try {
      const page = await invoke<SetPage>("get_set_page", { connectionId, key, cursor: 0 });
      if (id !== loadId) return;
      members = page.members;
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
      const page = await invoke<SetPage>("get_set_page", { connectionId, key, cursor });
      if (id !== loadId) return;
      // SSCAN may repeat a member across pages.
      const seen = new Set(members);
      members = [...members, ...page.members.filter((m) => !seen.has(m))];
      cursor = page.cursor;
      total = page.total;
    } catch (e) {
      toasts.add(String(e), "error");
    } finally {
      loadingMore = false;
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
          placeholder="Filter members..."
          aria-label="Filter members"
        />
      </label>
      <span class="vw-count">
        {#if filter}
          {filtered.length} of {members.length} loaded
        {:else if cursor !== 0}
          {members.length.toLocaleString()} of {total.toLocaleString()} members
        {:else}
          {members.length} {members.length === 1 ? "member" : "members"}
        {/if}
      </span>

      <div class="vw-actions">
        <CsvActions
          onimport={handleImportCsv}
          onexport={() => exportCsv(`${key.split(':').pop()}_set`, ['Member'], filtered.map(m => [m]))}
          exportTitle={cursor !== 0 ? `Exports only the ${members.length.toLocaleString()} loaded members` : "Export to CSV"}
        />
      </div>
    </div>

    <div class="vw-toolbar">
      <div class="vw-field">
        <input
          class="vw-input"
          type="text"
          bind:value={newMember}
          placeholder="New member..."
          aria-label="New member"
          onkeydown={(e) => e.key === "Enter" && addMember()}
        />
      </div>
      <button class="btn btn-primary" onclick={addMember} disabled={mutating || !newMember.trim()}>
        <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="12" y1="5" x2="12" y2="19"></line><line x1="5" y1="12" x2="19" y2="12"></line></svg>
        Add Member
      </button>
    </div>

    {#if filtered.length === 0}
      <div class="state-msg">No members found</div>
    {:else}
      <div class="vw-table-wrap">
        <table class="data-table vw-table">
          <thead>
            <tr>
              <th>Member</th>
              <th class="vw-col-actions"><span class="sr-only">Actions</span></th>
            </tr>
          </thead>
          <tbody>
            {#each filtered as member (member)}
              <tr>
                <td><div class="vw-cell-value"><SyntaxValue value={member} /></div></td>
                <td class="vw-col-actions">
                  <div class="vw-row-actions">
                    <button
                      class="icon-btn danger"
                      onclick={() => removeMember(member)}
                      disabled={mutating}
                      title="Remove member"
                      aria-label="Remove member {member}"
                    ><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path></svg></button>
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
          {loadingMore ? "Loading..." : "Load more members"}
        </button>
        {#if filter}
          <span class="vw-note">The filter only searches the loaded members.</span>
        {/if}
      </div>
    {/if}
  {/if}
</div>
